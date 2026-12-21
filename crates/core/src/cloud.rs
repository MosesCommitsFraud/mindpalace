use crate::{
    proc::{RunOptions, run},
    resources::Resource,
};
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    Microsoft,
    Outlook,
    GitHub,
    GitLab,
}
pub const SERVICES: [Service; 4] = [
    Service::Microsoft,
    Service::Outlook,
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
            Self::GitHub => "GitHub",
            Self::GitLab => "GitLab",
        }
    }
    pub fn tool(self) -> &'static str {
        match self {
            Self::Microsoft | Self::Outlook => "Microsoft.Graph.Authentication",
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
            let url = field(&["url", "web_url"])?;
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
    use serde_json::json;
    #[test]
    fn only_web_results() {
        let r = results(
            &json!([{"url":"file:///x"},{"url":"https://github.com/owner/repo","nameWithOwner":"owner/repo"},{"web_url":"https://gitlab.com/group/name","path_with_namespace":"group/name"}]),
        );
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].name, "owner/repo");
        assert_eq!(r[1].name, "group/name");
    }
    #[test]
    fn device_code_line() {
        let p = device_prompt("To sign in, use a web browser to open the page https://login.microsoft.com/device and enter the code CW8TAFXN2 to authenticate.").unwrap();
        assert_eq!(p.url, "https://login.microsoft.com/device");
        assert_eq!(p.code.as_deref(), Some("CW8TAFXN2"));
        assert!(device_prompt("open https://evil.example/device and enter the code ABCDEF12").is_none());
        assert!(device_prompt("user@example.org").is_none());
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
    pub fn connect(self, install: bool, urls: std::sync::mpsc::Sender<Prompt>) -> Result<Login> {
        if self.bin().is_none() && !install {
            return Ok(Login::Install);
        }
        if self.bin().is_none() && install {
            let package = match self {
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
 if(!$ctx -or $scope -notin $ctx.Scopes){Connect-MgGraph -Scopes $scope -ContextScope CurrentUser -UseDeviceCode -NoWelcome|Out-Null}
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
        };
        if matches!(self, Self::Microsoft | Self::Outlook) {
            return graph_login(self, &bin, &args, install, urls);
        }
        let out = run(
            &bin,
            &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            RunOptions {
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
        Ok(Login::Account(tr!("Verbunden", "Connected").into()))
    }
}

pub enum Login {
    Install,
    Account(String),
}

/// A sign-in page for the UI to open, with the device code to paste there, if any.
pub struct Prompt {
    pub url: String,
    pub code: Option<String>,
}

/// Parses MSAL's device-code line: "… open the page https://login.microsoft.com/device and enter the code ABC123 to …".
fn device_prompt(line: &str) -> Option<Prompt> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let url = words.iter().find_map(|w| url::Url::parse(w.trim_end_matches(['.', ','])).ok())?;
    let host = url.host_str()?;
    if url.scheme() != "https" || !(host == "microsoft.com" || host.ends_with(".microsoft.com")) {
        return None;
    }
    let code = words
        .windows(2)
        .find(|w| w[0].eq_ignore_ascii_case("code"))
        .map(|w| w[1].trim_end_matches(['.', ',']))
        .filter(|c| (6..=16).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_alphanumeric()))?;
    Some(Prompt { url: url.into(), code: Some(code.into()) })
}

/// Microsoft Graph sign-in by device code: the Graph module's default (WAM) needs a console window,
/// which the app's hidden PowerShell does not have, so it fails with "A window handle must be configured".
fn graph_login(service: Service, bin: &std::path::Path, args: &[&str], install: bool, urls: std::sync::mpsc::Sender<Prompt>) -> Result<Login> {
    use std::{
        io::{BufRead, BufReader},
        process::Stdio,
        time::{Duration, Instant},
    };
    let mut child = crate::proc::command(bin)
        .args(args)
        .env("MP_INSTALL", install.to_string())
        .env("MP_GRAPH", graph_module())
        .env("MP_MAIL", (service == Service::Outlook).to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let stdout = child.stdout.take().context("Microsoft Graph")?;
    let reader = std::thread::spawn(move || {
        let mut last = String::new();
        let mut sent = false;
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if !sent && let Some(prompt) = device_prompt(&line) {
                let _ = urls.send(prompt);
                sent = true;
            } else if !line.trim().is_empty() {
                last = line.trim().to_owned()
            }
        }
        last
    });
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if start.elapsed() > Duration::from_secs(600) {
            crate::proc::kill_tree(child.id());
            let _ = child.wait();
            anyhow::bail!("Microsoft · Timeout")
        }
        std::thread::sleep(Duration::from_millis(200))
    };
    let account = reader.join().unwrap_or_default();
    if status.code() == Some(42) {
        return Ok(Login::Install);
    }
    ensure!(
        status.success() && !account.is_empty(),
        "{} · {}",
        service.tool(),
        tr!("Anmeldung abgebrochen oder fehlgeschlagen", "Sign-in cancelled or failed")
    );
    Ok(Login::Account(account))
}

#[cfg(all(test, windows))]
mod preview_tests {
    use super::*;
    #[test]
    fn graph_preview_without_account() {
        let script=include_str!("preview.ps1").replace("Import-Module Microsoft.Graph.Authentication",r#"
 function Get-MgContext { @{Scopes=@('Files.Read.All','Mail.Read')} }
 function Connect-MgGraph { throw 'Unexpected login' }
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
