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

    fn bin(self) -> Option<PathBuf> {
        if matches!(self, Self::Microsoft | Self::Outlook) {
            let path = PathBuf::from(std::env::var_os("SystemRoot")?).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
            return path.is_file().then_some(path);
        }
        std::env::split_paths(&std::env::var_os("PATH")?)
            .filter(|p| p.is_absolute())
            .map(|p| p.join(format!("{}.exe", self.tool())))
            .find(|p| p.is_file())
    }
    fn execute(self, args: &[&str], query: &str) -> Result<Value> {
        let bin = self
            .bin()
            .with_context(|| format!("{} · {}", self.tool(), tr!("nicht installiert", "not installed")))?;
        let out = run(
            &bin,
            &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            RunOptions {
                env: vec![
                    ("MP_QUERY".into(), query.into()),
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
            !q.is_empty() && q.len() <= 500 && !q.contains(char::is_control),
            "{}",
            tr!("Suchbegriff eingeben", "Enter a search term")
        );
        let data = match self {
            Self::Microsoft | Self::Outlook => {
                self.execute(&["-NoProfile", "-NonInteractive", "-Command", include_str!("cloud.ps1")], q)?
            }
            Self::Drive => {
                let escaped = q.replace('\\', "\\\\").replace('\'', "\\'");
                let params = json!({"q":format!("trashed = false and name contains '{escaped}'"),"pageSize":10,"fields":"files(name,webViewLink)","includeItemsFromAllDrives":true,"supportsAllDrives":true});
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
            if let Some(name) = field(&["fullName", "path_with_namespace", "name"]).filter(|s| !s.trim().is_empty()) {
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
 function Get-MgContext { @{Scopes=@('Files.Read.All','Mail.ReadBasic')} }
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
