use crate::{
    proc::{RunOptions, run},
    resources::Resource,
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    Microsoft,
    Outlook,
    Drive,
    Gmail,
    GitHub,
    GitLab,
}
pub const SERVICES: [Service; 6] = [
    Service::Microsoft,
    Service::Outlook,
    Service::Drive,
    Service::Gmail,
    Service::GitHub,
    Service::GitLab,
];
fn bundled(name: &str) -> Option<PathBuf> {
    let path = std::env::current_exe().ok()?.parent()?.join("mindpalace-tools").join(name);
    path.is_file().then_some(path)
}

fn graph_module() -> String {
    bundled(r"Microsoft.Graph.Authentication\Microsoft.Graph.Authentication.psd1")
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

impl Service {
    pub fn name(self) -> &'static str {
        match self {
            Self::Microsoft => "OneDrive / SharePoint",
            Self::Outlook => "Outlook",
            Self::Drive => "Google Drive",
            Self::Gmail => "Gmail",
            Self::GitHub => "GitHub",
            Self::GitLab => "GitLab",
        }
    }
    pub fn tool(self) -> &'static str {
        match self {
            Self::Microsoft | Self::Outlook => "Microsoft.Graph.Authentication",
            Self::Drive | Self::Gmail => "gws",
            Self::GitHub => "gh",
            Self::GitLab => "glab",
        }
    }

    pub(crate) fn bin(self) -> Option<PathBuf> {
        if matches!(self, Self::Microsoft | Self::Outlook) {
            let path = PathBuf::from(std::env::var_os("SystemRoot")?).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
            return path.is_file().then_some(path);
        }
        if let Some(bin) = bundled(&format!("{}.exe", self.tool())) {
            return Some(bin);
        }
        let local = dirs::data_local_dir().unwrap_or_default();
        let programs = std::env::var_os("ProgramFiles").map(PathBuf::from).unwrap_or_default();
        std::env::split_paths(&std::env::var_os("PATH")?)
            .chain([
                local.join(r"Microsoft\WinGet\Links"),
                programs.join("GitHub CLI"),
                programs.join("glab"),
            ])
            .filter(|p| p.is_absolute())
            .map(|p| p.join(format!("{}.exe", self.tool())))
            .find(|p| p.is_file())
    }
    pub(crate) fn execute(self, args: &[&str], query: &str) -> Result<Value> {
        let bin = self
            .bin()
            .with_context(|| format!("{} · {}", self.tool(), tr!("nicht installiert", "not installed")))?;
        let out = run(
            &bin,
            &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            RunOptions {
                env: vec![
                    ("MP_QUERY".into(), query.into()),
                    ("MP_GRAPH".into(), graph_module()),
                    ("MP_MAIL".into(), (self == Self::Outlook).to_string()),
                    ("GH_PROMPT_DISABLED".into(), "1".into()),
                ],
                ..Default::default()
            },
        );
        ensure!(
            out.code == Some(0),
            "{} · {}",
            self.tool(),
            tr!(
                "Installation, Anmeldung und Leserechte prüfen",
                "Check installation, sign-in and read permissions"
            )
        );
        Ok(serde_json::from_str(out.stdout.trim_start_matches('\u{feff}'))?)
    }
    pub fn search(self, q: &str) -> Result<Vec<Resource>> {
        let q = q.trim();
        ensure!(
            q.len() <= 500 && !q.contains(char::is_control),
            "{}",
            tr!("Suchbegriff eingeben", "Enter a search term")
        );
        let data = match self {
            Self::Microsoft | Self::Outlook => {
                self.execute(&["-NoProfile", "-NonInteractive", "-Command", include_str!("cloud.ps1")], q)?
            }
            Self::Drive => {
                let escaped = q.replace('\\', "\\\\").replace('\'', "\\'");
                let filter = if q.is_empty() {
                    "trashed = false".into()
                } else {
                    format!("trashed = false and name contains '{escaped}'")
                };
                let params = json!({"q":filter,"orderBy":"modifiedTime desc","pageSize":10,"fields":"files(name,webViewLink)","includeItemsFromAllDrives":true,"supportsAllDrives":true});
                self.execute(&["drive", "files", "list", "--params", &params.to_string()], "")?["files"].take()
            }
            Self::Gmail => {
                let list = self.execute(
                    &[
                        "gmail",
                        "users",
                        "messages",
                        "list",
                        "--params",
                        &json!({"userId":"me","maxResults":5,"q":q}).to_string(),
                    ],
                    "",
                )?;
                let mut links = vec![];
                for item in list["messages"].as_array().into_iter().flatten().take(5) {
                    let Some(id) = item["id"].as_str().filter(|s| s.bytes().all(|b| b.is_ascii_hexdigit())) else {
                        continue;
                    };
                    let msg = self.execute(
                        &[
                            "gmail",
                            "users",
                            "messages",
                            "get",
                            "--params",
                            &json!({"userId":"me","id":id,"format":"metadata","metadataHeaders":["Subject"],"fields":"payload(headers)"})
                                .to_string(),
                        ],
                        "",
                    )?;
                    let title = msg.pointer("/payload/headers/0/value").and_then(Value::as_str).unwrap_or("Gmail");
                    links.push(json!({"name":title,"url":format!("https://mail.google.com/mail/u/0/#all/{id}")}));
                }
                Value::Array(links)
            }
            Self::GitHub if q.is_empty() => self.execute(&["repo", "list", "--limit", "10", "--json", "nameWithOwner,url"], "")?,
            Self::GitLab if q.is_empty() => self.execute(&["repo", "list", "--per-page", "10", "-F", "json"], "")?,
            Self::GitHub => self.execute(&["search", "repos", "--limit", "10", "--json", "fullName,url", "--", q], "")?,
            Self::GitLab => self.execute(&["repo", "search", "--per-page", "10", "-F", "json", &format!("--search={q}")], "")?,
        };
        Ok(results(&data))
    }
}
fn results(data: &Value) -> Vec<Resource> {
    data.as_array()
        .into_iter()
        .flatten()
        .take(10)
        .filter_map(|row| {
            let field = |names: &[&str]| names.iter().find_map(|k| row[*k].as_str());
            let url = field(&["url", "webViewLink", "web_url"])?;
            let mut r = Resource::paste(url.into(), true).ok()?;
            if let Some(name) = field(&["nameWithOwner", "fullName", "path_with_namespace", "name"]).filter(|s| !s.trim().is_empty()) {
                r.name = name.into()
            }
            Some(r)
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_web_results() {
        let r = results(
            &json!([{"url":"file:///x"},{"webViewLink":"https://drive.google.com/file/d/123","name":"Doc"},{"web_url":"https://gitlab.com/group/name","path_with_namespace":"group/name"}]),
        );
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].name, "Doc");
        assert_eq!(r[1].name, "group/name");
    }
}
#[cfg(all(test, windows))]
mod graph_tests {
    use super::*;
    #[test]
    fn graph_search_without_network() {
        let bin = Service::Microsoft.bin().unwrap();
        let script = include_str!("cloud.ps1").replace(
            "Import-Module Microsoft.Graph.Authentication",
            r#"
 function Get-MgContext { @{Scopes=@('Files.Read.All','Mail.Read')} }
 function Connect-MgGraph { throw 'Unexpected login' }
 function Invoke-MgGraphRequest {
 param($Method,$Uri,$Body,$ContentType)
 if ($Method -eq 'GET') {
 if ($Uri -notlike '*%22example%22') { throw 'Bad URL' }
 return @{value=@(@{subject='Mail'; webLink='https://outlook.office.com/test'})}
 }
 if (($Body | ConvertFrom-Json).requests[0].query.queryString -ne 'example') { throw 'Bad query' }
 return @{value=@(@{hitsContainers=@(@{hits=@(@{resource=@{name='File';webUrl='https://tenant.sharepoint.com/test'}})})})}
 }
 "#,
        );
        for (mail, title) in [("true", "Mail"), ("false", "File")] {
            let out = run(
                &bin,
                &["-NoProfile".into(), "-NonInteractive".into(), "-Command".into(), script.clone()],
                RunOptions {
                    env: vec![("MP_QUERY".into(), "example".into()), ("MP_MAIL".into(), mail.into())],
                    ..Default::default()
                },
            );
            assert_eq!(out.code, Some(0), "{}", out.stderr);
            let rows = results(&serde_json::from_str(&out.stdout).unwrap());
            assert_eq!(rows[0].name, title)
        }
    }
}

pub fn pick_local(root: &std::path::Path, folder: bool) -> Result<Vec<PathBuf>> {
    let bin = Service::Microsoft.bin().context("Windows PowerShell")?;
    let script = r#"
 $ErrorActionPreference='Stop'
 [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
 Add-Type -AssemblyName System.Windows.Forms
 [Windows.Forms.Application]::EnableVisualStyles()
 if ($env:MP_FOLDER -eq 'true') {
 $dlg=New-Object Windows.Forms.FolderBrowserDialog
 $dlg.SelectedPath=$env:MP_ROOT
 $dlg.ShowNewFolderButton=$false
 if ($dlg.ShowDialog() -eq 'OK') { $dlg.SelectedPath }
 } else {
 $dlg=New-Object Windows.Forms.OpenFileDialog
 $dlg.InitialDirectory=$env:MP_ROOT
 $dlg.Multiselect=$true
 if ($dlg.ShowDialog() -eq 'OK') { $dlg.FileNames }
 }
 "#;
    let out = run(
        &bin,
        &["-NoProfile".into(), "-STA".into(), "-Command".into(), script.into()],
        RunOptions {
            env: vec![
                ("MP_ROOT".into(), root.to_string_lossy().into()),
                ("MP_FOLDER".into(), folder.to_string()),
            ],
            timeout: std::time::Duration::from_secs(900),
            ..Default::default()
        },
    );
    ensure!(out.code == Some(0), "{}", tr!("Auswahl fehlgeschlagen", "Picker failed"));
    Ok(out.stdout.lines().map(PathBuf::from).filter(|p| p.is_absolute()).collect())
}
impl Service {
    pub fn connect(self, install: bool, client: Option<PathBuf>, urls: std::sync::mpsc::Sender<String>) -> Result<Login> {
        if self.bin().is_none() && !install {
            return Ok(Login::Install);
        }
        if self.bin().is_none() && install {
            let package = match self {
                Self::Drive | Self::Gmail => "Google.WorkspaceCLI",
                Self::GitHub => "GitHub.cli",
                Self::GitLab => "GLab.GLab",
                _ => anyhow::bail!("Windows PowerShell"),
            };
            let winget = dirs::data_local_dir().context("Windows")?.join(r"Microsoft\WindowsApps\winget.exe");
            let install_result = run(
                &winget,
                &[
                    "install",
                    "--source",
                    "winget",
                    "--id",
                    package,
                    "--exact",
                    "--silent",
                    "--disable-interactivity",
                ]
                .map(String::from),
                RunOptions {
                    timeout: std::time::Duration::from_secs(300),
                    ..Default::default()
                },
            );
            ensure!(
                install_result.code == Some(0),
                "WinGet · {package} · {}",
                tr!("Installation fehlgeschlagen", "Installation failed")
            );
        }
        let bin = self
            .bin()
            .with_context(|| format!("{} · {}", self.tool(), tr!("nicht installiert", "not installed")))?;
        if matches!(self, Self::Drive | Self::Gmail) {
            return google_login(self, &bin, client, urls);
        }
        if self == Self::GitHub
            && let Ok(profile) = self.execute(&["api", "--hostname", "github.com", "user"], "")
            && let Some(login) = profile["login"].as_str()
        {
            return Ok(Login::Account(login.into()));
        }
        let args: Vec<&str> = match self {
            Self::Microsoft | Self::Outlook => vec![
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                r#"
 $ErrorActionPreference='Stop'
 $ProgressPreference='SilentlyContinue'
 [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
 if (!$env:MP_GRAPH -and !(Get-Module -ListAvailable Microsoft.Graph.Authentication)) {
 if ($env:MP_INSTALL -ne 'true') {exit 42}
 if (!(Get-PackageProvider -ListAvailable -Name NuGet -ErrorAction SilentlyContinue)) {Install-PackageProvider -Name NuGet -Scope CurrentUser -Force | Out-Null}
 Install-Module Microsoft.Graph.Authentication -Scope CurrentUser -Repository PSGallery -Force
 }
 if ($env:MP_GRAPH) { Import-Module -Name $env:MP_GRAPH } else { Import-Module Microsoft.Graph.Authentication }
 $scope=if($env:MP_MAIL -eq 'true'){'Mail.Read'}else{'Files.Read.All'}
 $ctx=Get-MgContext
 if(!$ctx -or $scope -notin $ctx.Scopes){Connect-MgGraph -Scopes $scope -ContextScope CurrentUser -NoWelcome|Out-Null}
 $ctx=Get-MgContext
 if (!$ctx.Account -or $scope -notin $ctx.Scopes){throw 'Missing consent'}
 $ctx.Account
 "#,
            ],
            Self::GitHub => vec![
                "auth",
                "login",
                "--hostname",
                "github.com",
                "--web",
                "--clipboard",
                "--git-protocol",
                "https",
                "--skip-ssh-key",
            ],
            Self::GitLab => vec!["auth", "login", "--hostname", "gitlab.com", "--web", "--git-protocol", "https"],
            Self::Drive | Self::Gmail => unreachable!(),
        };
        let out = run(
            &bin,
            &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            RunOptions {
                env: vec![
                    ("MP_INSTALL".into(), install.to_string()),
                    ("MP_GRAPH".into(), graph_module()),
                    ("MP_MAIL".into(), (self == Self::Outlook).to_string()),
                ],
                timeout: std::time::Duration::from_secs(300),
                ..Default::default()
            },
        );
        if out.code == Some(42) {
            return Ok(Login::Install);
        }
        ensure!(
            out.code == Some(0),
            "{} · {}",
            self.tool(),
            tr!("Anmeldung abgebrochen oder fehlgeschlagen", "Sign-in cancelled or failed")
        );
        if matches!(self, Self::Microsoft | Self::Outlook) {
            return Ok(Login::Account(out.stdout.trim().to_owned()));
        }
        Ok(Login::Account(tr!("Verbunden", "Connected").into()))
    }
}

pub enum Login {
    Install,
    Client,
    Account(String),
}

fn google_login(service: Service, bin: &std::path::Path, client: Option<PathBuf>, urls: std::sync::mpsc::Sender<String>) -> Result<Login> {
    use std::{
        io::{BufRead, BufReader},
        process::Stdio,
        time::{Duration, Instant},
    };
    let config = std::env::var_os("GOOGLE_WORKSPACE_CLI_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".config/gws")))
        .context("Google Workspace")?;
    let mut cmd = crate::proc::command(bin);
    if let Some(path) = client {
        let json: Value = serde_json::from_slice(&crate::resources::read_file(&path)?)?;
        let desktop = &json["installed"];
        let id = desktop["client_id"]
            .as_str()
            .filter(|v| v.ends_with(".apps.googleusercontent.com"))
            .context("Google Desktop OAuth client_id")?;
        let secret = desktop["client_secret"].as_str().context("Google Desktop OAuth client_secret")?;
        cmd.env("GOOGLE_WORKSPACE_CLI_CLIENT_ID", id)
            .env("GOOGLE_WORKSPACE_CLI_CLIENT_SECRET", secret);
    } else if !config.join("client_secret.json").is_file() && std::env::var_os("GOOGLE_WORKSPACE_CLI_CLIENT_ID").is_none() {
        return Ok(Login::Client);
    }
    let mut child = cmd
        .args([
            "auth",
            "login",
            "--readonly",
            "-s",
            if service == Service::Drive { "drive" } else { "gmail" },
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    let stderr = child.stderr.take().context("Google OAuth")?;
    std::thread::spawn(move || {
        let mut sent = false;
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if !sent
                && let Ok(url) = url::Url::parse(line.trim())
                && url.scheme() == "https"
                && url.host_str() == Some("accounts.google.com")
            {
                let _ = urls.send(url.into());
                sent = true
            }
        }
    });
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(
                status.success(),
                "Google OAuth · {}",
                tr!("Anmeldung fehlgeschlagen", "Sign-in failed")
            );
            break;
        }
        if start.elapsed() > Duration::from_secs(300) {
            crate::proc::kill_tree(child.id());
            let _ = child.wait();
            anyhow::bail!("Google OAuth · Timeout")
        }
        std::thread::sleep(Duration::from_millis(200))
    }
    Ok(Login::Account(tr!("Verbunden", "Connected").into()))
}

#[cfg(all(test, windows))]
mod preview_tests {
    use super::*;
    #[test]
    fn graph_preview_without_account() {
        let script=include_str!("preview.ps1").replace("Import-Module Microsoft.Graph.Authentication",r#"
 function Invoke-MgGraphRequest {
 param($Method,$Uri,$Headers)
 if ($Uri -like '*/me/messages/id*'){return @{subject='Example'; from=@{emailAddress=@{address='test@example.org'}};body=@{content='Hello'}}}
 if ($Uri -like '*/shares/id/driveItem'){return @{name='Document';size=20}}
 throw 'Bad URL'
 }
 "#);
        for mail in [true, false] {
            let result = run(
                &Service::Microsoft.bin().unwrap(),
                &["-NoProfile".into(), "-NonInteractive".into(), "-Command".into(), script.clone()],
                RunOptions {
                    env: vec![("MP_QUERY".into(), "id".into()), ("MP_MAIL".into(), mail.to_string())],
                    ..Default::default()
                },
            );
            assert_eq!(result.code, Some(0), "{}", result.stderr);
            let item: Value = serde_json::from_str(&result.stdout).unwrap();
            if mail {
                assert!(item["text"].as_str().unwrap().contains("Hello"))
            } else {
                assert_eq!(item["name"], "Document")
            }
        }
    }
}
