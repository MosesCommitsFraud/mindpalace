// Previews are fetched only on demand. Public pages never receive provider credentials.
use crate::{cloud::Service, import::mime::html_to_text, resources::provider};
use anyhow::{Context, Result, ensure};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use serde_json::{Value, json};
use std::io::{Cursor, Read};
use url::Url;

const LIMIT: u64 = 8 * 1024 * 1024;
fn word(bytes: &[u8]) -> Result<String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
    let mut xml = String::new();
    archive.by_name("word/document.xml")?.take(LIMIT).read_to_string(&mut xml)?;
    Ok(html_to_text(&xml.replace("</w:p>", "</p>")))
}
pub(crate) fn text(name: &str, bytes: &[u8]) -> Result<String> {
    if bytes.starts_with(b"%PDF-") {
        let doc = lopdf::Document::load_mem(bytes)?;
        let pages: Vec<_> = doc.get_pages().into_keys().take(3).collect();
        let body = doc.extract_text(&pages)?;
        if !body.trim().is_empty() {
            return Ok(body);
        }
    }
    if name.to_lowercase().ends_with(".docx") {
        return word(bytes);
    }
    if let Ok(s) = std::str::from_utf8(bytes)
        && !s.contains('\0')
    {
        return Ok(s.into());
    }
    Ok(format!(
        "{} · {} Bytes\n{}",
        name,
        bytes.len(),
        tr!("Keine Textvorschau verfügbar", "No text preview available")
    ))
}
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id != "." && id != ".." && id.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-=".contains(&c))
}
fn github_path(parts: &[&str]) -> Option<String> {
    let [owner, repo, tail @ ..] = parts else { return None };
    if !valid_id(owner) || !valid_id(repo) {
        return None;
    }
    let base = format!("repos/{owner}/{repo}");
    match tail {
        [] | [""] => Some(format!("{base}/readme")),
        ["blob", branch, path @ ..] if valid_id(branch) && !path.is_empty() && path.iter().all(|x| valid_id(x)) => {
            Some(format!("{base}/contents/{}?ref={branch}", path.join("/")))
        }
        ["issues" | "pull", id] if id.parse::<u64>().is_ok() => Some(format!("{base}/issues/{id}")),
        _ => None,
    }
}
fn github(path: &str) -> Result<String> {
    let data = Service::GitHub
        .execute(&["api", "--hostname", "github.com", path], "")
        .or_else(|_| -> Result<Value> {
            let resp = ureq::AgentBuilder::new()
                .redirects(0)
                .timeout(std::time::Duration::from_secs(12))
                .build()
                .get(&format!("https://api.github.com/{path}"))
                .set("User-Agent", "Mindpalace")
                .call()?;
            Ok(serde_json::from_reader(resp.into_reader().take(LIMIT))?)
        })?;
    if let Some(title) = data["title"].as_str() {
        return Ok(format!("{}\n\n{}", title, data["body"].as_str().unwrap_or("")));
    }
    let name = data["name"].as_str().unwrap_or("GitHub");
    let content = data["content"]
        .as_str()
        .filter(|s| !s.is_empty())
        .context("GitHub · Datei nicht verfügbar")?;
    text(name, &STANDARD.decode(content.replace(['\n', '\r'], ""))?)
}
fn graph(link: &str, url: &Url, mail: bool) -> Result<String> {
    let service = if mail { Service::Outlook } else { Service::Microsoft };
    let id = if mail {
        let raw = url
            .query_pairs()
            .find(|(k, _)| k.eq_ignore_ascii_case("itemid") || k.eq_ignore_ascii_case("id"))
            .map(|(_, v)| v.into_owned())
            .or_else(|| url.path_segments()?.rev().find(|s| s.len() > 15).map(str::to_string))
            .context("Outlook · Nachrichtenlink erforderlich")?;
        url::form_urlencoded::byte_serialize(raw.replace("%3D", "=").replace("%2B", "+").replace("%2F", "/").as_bytes()).collect::<String>()
    } else {
        format!("u!{}", URL_SAFE_NO_PAD.encode(link))
    };
    let item = service.execute(&["-NoProfile", "-NonInteractive", "-Command", include_str!("preview.ps1")], &id)?;
    if let Some(body) = item["text"].as_str() {
        return Ok(body.to_string());
    }
    let name = item["name"].as_str().unwrap_or("OneDrive");
    if let Some(encoded) = item["data"].as_str() {
        return text(name, &STANDARD.decode(encoded)?);
    }
    Ok(format!("{name}\n{} Bytes\n{}", item["size"], link))
}
fn drive(id: &str) -> Result<String> {
    ensure!(valid_id(id), "Google Drive · ID");
    let file = Service::Drive.execute(
        &[
            "drive",
            "files",
            "get",
            "--params",
            &json!({"fileId":id,"fields":"name,mimeType,size,description","supportsAllDrives":true}).to_string(),
        ],
        "",
    )?;
    let name = file["name"].as_str().unwrap_or("Google Drive");
    let mime = file["mimeType"].as_str().unwrap_or("");
    let (action, params) = match mime {
        "application/vnd.google-apps.document" => ("export", json!({"fileId":id,"mimeType":"text/plain"})),
        "application/vnd.google-apps.spreadsheet" => ("export", json!({"fileId":id,"mimeType":"text/csv"})),
        _ if file["size"]
            .as_str()
            .and_then(|s| s.parse::<u64>().ok())
            .is_some_and(|n| n <= LIMIT) =>
        {
            ("get", json!({"fileId":id,"alt":"media","supportsAllDrives":true}))
        }
        _ => return Ok(format!("{name}\n{mime}\n{}", file["description"].as_str().unwrap_or(""))),
    };
    let temp = std::env::temp_dir().join(crate::model::uid());
    let result = Service::Drive.execute(
        &[
            "drive",
            "files",
            action,
            "--params",
            &params.to_string(),
            "--output",
            &temp.to_string_lossy(),
        ],
        "",
    );
    let bytes = crate::resources::read_file(&temp);
    let _ = std::fs::remove_file(temp);
    match bytes {
        Ok(b) => text(name, &b),
        Err(e) => {
            result?;
            Err(e)
        }
    }
}
fn public_address(ip: std::net::IpAddr) -> bool {
    // Use only public IPv4 destinations, checked on the actual socket resolver.
    let std::net::IpAddr::V4(v) = ip else { return false };
    !v.is_private()
        && !v.is_loopback()
        && !v.is_link_local()
        && !v.is_documentation()
        && !matches!(
            v.octets(),
            [0 | 224..=255, ..] | [100, 64..=127, ..] | [192, 0, 0, _] | [192, 88, 99, _] | [198, 18..=19, ..]
        )
}
fn page(url: &Url) -> Option<String> {
    use std::net::ToSocketAddrs;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.domain()?.ends_with(".invalid")
    {
        return None;
    }
    let res = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(std::time::Duration::from_secs(10))
        .resolver(|host: &str| Ok(host.to_socket_addrs()?.filter(|addr| public_address(addr.ip())).collect()))
        .build()
        .get(url.as_str())
        .set("User-Agent", "Mindpalace")
        .call()
        .ok()?;
    if res.status() != 200 {
        return None;
    }
    let kind = res.content_type().to_owned();
    if !kind.starts_with("text/") && kind != "application/json" {
        return None;
    }
    let mut bytes = Vec::new();
    res.into_reader().take(512 * 1024).read_to_end(&mut bytes).ok()?;
    let s = String::from_utf8_lossy(&bytes);
    let body = if kind == "text/html" { html_to_text(&s) } else { s.into_owned() };
    (!body.trim().is_empty()).then_some(body)
}
pub fn web(link: &str) -> Result<String> {
    let url = Url::parse(link)?;
    let host = url.host_str().unwrap_or_default();
    let parts: Vec<_> = url.path_segments().into_iter().flatten().collect();
    match host {
        "github.com" | "www.github.com" => {
            if let Some(path) = github_path(&parts) {
                return github(&path);
            }
        }
        "gitlab.com" => {
            let split = parts.iter().position(|s| *s == "-").unwrap_or(parts.len());
            if split >= 2 && parts[..split].iter().all(|s| valid_id(s)) {
                let project = parts[..split].join("%2F");
                let endpoint = match &parts[split..] {
                    ["-", "blob", branch, file @ ..] if valid_id(branch) && file.iter().all(|s| valid_id(s)) => {
                        format!("projects/{project}/repository/files/{}?ref={branch}", file.join("%2F"))
                    }
                    _ => format!("projects/{project}/repository/files/README.md?ref=HEAD"),
                };
                let file = Service::GitLab.execute(&["api", "--hostname", "gitlab.com", &endpoint], "")?;
                return text(
                    file["file_name"].as_str().unwrap_or("GitLab"),
                    &STANDARD.decode(file["content"].as_str().context("GitLab")?)?,
                );
            }
        }
        "mail.google.com" => {
            let id = url.fragment().unwrap_or("").rsplit('/').next().unwrap_or("");
            ensure!(valid_id(id), "Gmail · ID");
            let item = Service::Gmail.execute(
                &[
                    "gmail",
                    "users",
                    "messages",
                    "get",
                    "--params",
                    &json!({"userId":"me","id":id,"format":"raw"}).to_string(),
                ],
                "",
            )?;
            let bytes = URL_SAFE_NO_PAD.decode(item["raw"].as_str().context("Gmail")?.trim_end_matches('='))?;
            ensure!(bytes.len() as u64 <= LIMIT, "Gmail · 8 MiB");
            let m = crate::import::parse_import_file("mail.eml", &bytes).map_err(|e| anyhow::anyhow!(e.0))?;
            return Ok(format!("{}\n{}\n\n{}", m.subject, m.from, m.body));
        }
        "drive.google.com" | "docs.google.com" => {
            if let Some(pair) = parts.windows(2).find(|p| p[0] == "d" || p[0] == "folders") {
                return drive(pair[1]);
            }
            if let Some((_, id)) = url.query_pairs().find(|(k, _)| k == "id") {
                return drive(&id);
            }
        }
        "outlook.office.com" | "outlook.office365.com" | "outlook.live.com" | "outlook.cloud.microsoft" => return graph(link, &url, true),
        "1drv.ms" | "onedrive.live.com" => return graph(link, &url, false),
        h if h.ends_with(".sharepoint.com") => return graph(link, &url, false),
        _ => (),
    }
    if let Some(content) = page(&url) {
        return Ok(content);
    }
    Ok(format!("{}\n{}\n\n{}", provider(link).unwrap_or_default(), url.path(), link))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embedded_pdf_preview_reads_three_pages() {
        use lopdf::{Document, Stream, dictionary};
        let mut doc = Document::with_version("1.5");
        let pages = doc.new_object_id();
        let font = doc.add_object(dictionary! {"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Helvetica"});
        let mut kids = Vec::<lopdf::Object>::new();
        for word in ["First", "Second", "Third", "Fourth"] {
            let stream = doc.add_object(Stream::new(
                dictionary! {},
                format!("BT /F1 12 Tf 12 150 Td ({word}) Tj ET").into_bytes(),
            ));
            kids.push(
                doc.add_object(dictionary! {
                    "Type"=>"Page","Parent"=>pages,"Contents"=>stream,
                    "Resources"=>dictionary!{"Font"=>dictionary!{"F1"=>font}}
                })
                .into(),
            );
        }
        doc.objects
            .insert(pages, dictionary! {"Type"=>"Pages","Kids"=>kids,"Count"=>4}.into());
        let root = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages});
        doc.trailer.set("Root", root);
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        let body = text("document.pdf", &bytes).unwrap();
        assert!(
            body.contains("First") && body.contains("Third") && !body.contains("Fourth"),
            "{body}"
        );
    }

    #[test]
    fn github_routes() {
        assert_eq!(github_path(&["a", "b"]).unwrap(), "repos/a/b/readme");
        assert_eq!(
            github_path(&["a", "b", "blob", "main", "src", "Dockerfile"]).unwrap(),
            "repos/a/b/contents/src/Dockerfile?ref=main"
        );
        assert!(github_path(&["a", "b", "blob", "main", "..", "x"]).is_none());
        assert!(github_path(&["a", "b", "issues", "3"]).unwrap().ends_with("/issues/3"));
    }
    #[test]
    fn private_hosts_are_not_requested() {
        for ip in ["127.0.0.1", "169.254.169.254", "10.0.0.2", "::1", "192.168.1.1", "100.64.0.1"] {
            assert!(!public_address(ip.parse().unwrap()))
        }
        assert!(public_address("8.8.8.8".parse().unwrap()));
    }
    #[test]
    fn no_unknown_fetch() {
        assert!(web("https://github.com.invalid/foo/bar").unwrap().contains("github.com.invalid"))
    }
}
