use anyhow::{Context, Result, bail};
use mindpalace_gateway::admin::{TEAM_DAYS, TEAM_PEOPLE};
use mindpalace_gateway::config::Config;
use mindpalace_gateway::mcp::{self, Running, State, Tools};
use mindpalace_gateway::server::{self, log};
use mindpalace_gateway::store::Store;
use mindpalace_link::ticket::palace_id;
use mindpalace_link::{Link, Ticket, ai, net};
use mindpalace_sync::seal::Kind;
use mindpalace_sync::{Change, PalaceKey, Stamp};
use serde_json::json;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const HELP: &str = "Mindpalace gateway: encrypted sync and access to your own AI

gateway [--config gateway.toml] <command>

  serve            run until stopped
  mcp              run and offer the operator's tools over MCP (stdio)
  invite           a code for the first device of a person, as text and QR code
  team-code [people] [days] [label]
                   one code for several people, each with a palace of their own; 20 people and 365 days if left out, 0 days = without end
  team-codes       list the team codes
  show-team-code <id>
  revoke-team-code <id>
  devices          list the paired devices
  revoke <id>      remove a device
  check            try the AI server (connection, model, answers in JSON) and the speech model
  status           what is running and what is missing
  try <code>       on another computer: use an invitation once to try the way to the gateway,
                   store and read something, ask the AI and the speech model, and clean up again

Settings: AI_BASE_URL, AI_MODEL, AI_API_KEY, AI_SCHEMA_IN_PROMPT, AI_CA_CERT, DICTATION_BASE_URL,
DICTATION_MODEL, DICTATION_API_KEY, RELAY_URL, STORAGE_LIMIT_MB, GATEWAY_DATA, GATEWAY_ADMIN_TOOLS";

/// Two gateways on the same data would answer with the same identity and lose devices to each other.
fn lock(dir: &Path) -> Result<Option<File>> {
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let f = File::create(dir.join("gateway.lock"))?;
    match f.try_lock() {
        Ok(()) => Ok(Some(f)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e).context("locking the data folder"),
    }
}

async fn stop_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate()).expect("signals");
        tokio::select! { _ = term.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c().await.ok();
}

async fn check(c: &Config) -> Result<()> {
    if !c.has_ai() && !c.has_dictation() {
        bail!("neither AI_BASE_URL nor DICTATION_BASE_URL is set");
    }
    if c.has_ai() {
        check_ai(c).await?;
    }
    if c.has_dictation() {
        let started = Instant::now();
        let (_, model) = c.dictation.transcribe(&ai::silence(), Some("en"), Duration::from_secs(120)).await.map_err(anyhow::Error::msg).context("dictation")?;
        println!("Dictation: ok, {model}, {} ms", started.elapsed().as_millis());
    }
    println!("Everything works.");
    Ok(())
}

async fn check_ai(c: &Config) -> Result<()> {
    let models = c.ai.models().await.map_err(anyhow::Error::msg)?;
    println!("Connection: ok\nModels: {}", models.join(", "));
    if !c.ai.model.is_empty() && !models.contains(&c.ai.model) {
        bail!("the server does not have the model {} (AI_MODEL)", c.ai.model);
    }
    let schema = json!({ "type": "object", "properties": { "title": { "type": "string" }, "urgent": { "type": "boolean" } }, "required": ["title", "urgent"], "additionalProperties": false });
    let a = c.ai.ask("check", "Note: call the plumber today, it is urgent. Give it a short title and say whether it is urgent.", &schema, None, Duration::from_secs(120)).await.map_err(anyhow::Error::msg)?;
    println!("Answer from {}: {}", a.model, a.data);
    if !c.ai.schema_in_prompt && !a.structured {
        println!("The server does not keep to response_format. It works, but AI_SCHEMA_IN_PROMPT=on saves the failed attempts.");
    }
    Ok(())
}

/// Proves the way from outside, without an iPhone. MINDPALACE_RELAY_ONLY=1 forces the detour over the relay.
async fn try_out(code: &str) -> Result<()> {
    let t = Ticket::parse(code).context("this code is incomplete or not one of Mindpalace's")?;
    if t.key.is_some() {
        bail!("this is the code of a paired device; please use an invitation of the gateway");
    }
    let key = PalaceKey::generate();
    let link = Link::new(&net::new_secret(), t.gateway).await?;
    let started = Instant::now();
    link.redeem(&t.code, &palace_id(&key), "gateway try").await?;
    println!("Connection: ok, {} ms", started.elapsed().as_millis());
    let change = Change { rec: "e/try".into(), field: "title".into(), value: "Test".into(), at: Stamp(1, 0, "try".into()), seen: None };
    let result = async {
        link.push(key.seal(Kind::Changes, std::slice::from_ref(&change))).await?;
        let back = link.pull(0).await?;
        if back.batches.first().and_then(|b| key.open(Kind::Changes, &b.data)) != Some(vec![change]) {
            bail!("the gateway returned something else than was stored");
        }
        println!("Storage: ok, encrypted");
        if link.ai_info().await?.0 {
            let started = Instant::now();
            let schema = r#"{"type":"object","properties":{"title":{"type":"string"}},"required":["title"],"additionalProperties":false}"#;
            let (json, model) = link.ai("check", "Note: call the plumber today. Give it a short title.", schema, None).await?;
            println!("AI: ok, {} ms, {}: {json}", started.elapsed().as_millis(), model.unwrap_or_default());
        } else {
            println!("AI: not set up at the gateway");
        }
        // a gateway before 0.3 does not know the question
        if link.dictation_ready().await.unwrap_or(false) {
            let started = Instant::now();
            link.transcribe(ai::silence(), Some("en")).await?;
            println!("Dictation: ok, {} ms", started.elapsed().as_millis());
        } else {
            println!("Dictation: not set up at the gateway");
        }
        println!("Way: {}", match link.is_direct().await { Some(true) => "direct", Some(false) => "over the relay", None => "unknown" });
        Ok(())
    }
    .await;
    // the trial palace goes away whatever happened
    link.forget().await.ok();
    link.close().await;
    result
}

fn main() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut file = std::env::var_os("GATEWAY_CONFIG").map(PathBuf::from);
    if let Some(i) = args.iter().position(|a| a == "--config") {
        if i + 1 >= args.len() {
            bail!("--config needs a file");
        }
        file = Some(args.remove(i + 1).into());
        args.remove(i);
    }
    let command = args.first().map_or("", String::as_str);
    if matches!(command, "" | "help" | "-h" | "--help") {
        println!("{HELP}");
        return Ok(());
    }
    if matches!(command, "version" | "--version") {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    // messages from the shared parts, in the operator's language
    if std::env::var("LANG").is_ok_and(|l| !l.starts_with("de")) {
        mindpalace_palace::i18n::set_lang(mindpalace_palace::i18n::Lang::En);
    }
    let config = Config::load(file.as_deref())?;
    tokio::runtime::Builder::new_multi_thread().enable_all().build()?.block_on(run(command, &args, config))
}

async fn run(command: &str, args: &[String], config: Config) -> Result<()> {
    if command == "try" {
        return try_out(args.get(1).context("which code? gateway try MP1-…")?).await;
    }
    if command == "check" {
        return check(&config).await;
    }
    if !matches!(command, "serve" | "mcp" | "invite" | "team-code" | "team-codes" | "show-team-code" | "revoke-team-code" | "devices" | "revoke" | "status") {
        bail!("unknown command {command}\n\n{HELP}");
    }
    let store = Arc::new(Store::open(&config.data)?);
    let running = State::new(Running::Elsewhere);
    let tools = Tools { config: config.clone(), store: store.clone(), running: running.clone() };
    match command {
        "serve" => {
            let Some(_lock) = lock(&config.data)? else { bail!("another gateway already uses {}", config.data.display()) };
            let (router, _server) = server::start(config, store).await?;
            log(format_args!("ready, id {}", router.endpoint().id()));
            stop_signal().await;
            log(format_args!("stopping"));
            router.shutdown().await.ok();
        }
        "mcp" => {
            // a platform may start several of these; one answers the devices, the others only offer the tools
            tokio::spawn(async move {
                let guard = loop {
                    match lock(&config.data) {
                        Ok(Some(l)) => break l,
                        Ok(None) => {}
                        Err(e) => log(format_args!("{e:#}")),
                    }
                    tokio::time::sleep(Duration::from_secs(5)).await;
                };
                running.set(Running::Starting);
                match server::start(config, store).await {
                    Ok((router, _server)) => {
                        running.set(Running::Here);
                        log(format_args!("ready, id {}", router.endpoint().id()));
                        let _keep = (guard, router);
                        std::future::pending::<()>().await;
                    }
                    Err(e) => log(format_args!("could not start: {e:#}")),
                }
            });
            tokio::select! { r = tools.run() => r?, _ = stop_signal() => {} }
        }
        "invite" => {
            let (t, secs) = server::invite(&store)?;
            show(&t)?;
            println!("Valid once, for {} minutes. On the first device: Mehr › Geräte (More › Devices).", secs / 60);
        }
        "team-code" => {
            let n = |i: usize, name: &str, default: i64| args.get(i).map_or(Ok(default), |a| a.parse().with_context(|| format!("{name} must be a number, not {a}")));
            let set = store.settings()?;
            let label = args.get(3..).unwrap_or_default().join(" ");
            let (t, info) = server::team_code(&store, &label, n(1, "people", set.team_people.unwrap_or(TEAM_PEOPLE))?, n(2, "days", set.team_days.unwrap_or(TEAM_DAYS))?)?;
            show(&t)?;
            println!("\"{}\": for {} people, valid {}. To show it again: gateway show-team-code {}. To withdraw it: gateway revoke-team-code {}", info.label, info.people, mcp::until(info.expires), info.id, info.id);
        }
        "team-codes" => println!("{}", tools.team_codes()?),
        "show-team-code" => println!("{}", server::team_code_again(&store, args.get(1).context("which code? gateway show-team-code <id>")?)?.0.to_text()),
        "revoke-team-code" => {
            let id = args.get(1).context("which code? gateway revoke-team-code <id>")?;
            if !store.revoke_team_code(id)? {
                bail!("there is no team code {id}");
            }
            println!("Withdrawn. Devices that are paired already stay.");
        }
        "devices" => println!("{}", tools.devices()?),
        "revoke" => {
            let id = args.get(1).context("which device? gateway revoke <id>")?;
            match store.remove(id)? {
                Some(d) => println!("Removed {}.", d.name),
                None => bail!("there is no device {id}"),
            }
        }
        _ => {
            running.set(if lock(&config.data)?.is_none() { Running::Here } else { Running::No });
            println!("{}", tools.status().await?);
        }
    }
    Ok(())
}

fn show(t: &Ticket) -> Result<()> {
    let code = t.to_text();
    let qr = qrcode::QrCode::with_error_correction_level(&code, qrcode::EcLevel::L)?;
    println!("{}\n{code}\n", render(&qr));
    Ok(())
}

/// Two rows of the code per line, dark on light whatever the colours of the terminal.
fn render(qr: &qrcode::QrCode) -> String {
    let (n, c) = (qr.width() as i32, qr.to_colors());
    let dark = |x: i32, y: i32| x >= 0 && y >= 0 && x < n && y < n && c[(y * n + x) as usize] == qrcode::Color::Dark;
    let mut out = String::new();
    for y in (-2..n + 2).step_by(2) {
        out.push_str("\x1b[30;107m");
        for x in -2..n + 2 {
            out.push(match (dark(x, y), dark(x, y + 1)) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                _ => ' ',
            });
        }
        out.push_str("\x1b[0m\n");
    }
    out
}
