//! Downloads from the file hosts creators share links to: Mega, Google Drive,
//! Dropbox, Pixeldrain, GoFile, MediaFire and plain file links.
//!
//! `resolve` turns a share link into the files behind it (a folder link
//! gives many); each comes with a direct URL, and Mega files with the key to
//! decrypt them, which never leaves this computer.

pub mod mega;

use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Host {
    Mega,
    Drive,
    Dropbox,
    Pixeldrain,
    Gofile,
    Mediafire,
    /// A link straight to a file (catbox and similar).
    Direct,
}

impl Host {
    pub fn name(self) -> &'static str {
        match self {
            Host::Mega => "Mega",
            Host::Drive => "Google Drive",
            Host::Dropbox => "Dropbox",
            Host::Pixeldrain => "Pixeldrain",
            Host::Gofile => "GoFile",
            Host::Mediafire => "MediaFire",
            Host::Direct => "Direct",
        }
    }
}

/// One file behind a share link.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostFile {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub size: Option<u64>,
    /// Sub-folder inside a shared folder ("" at the top).
    #[serde(default)]
    pub folder: String,
    /// Extra request headers (GoFile needs its token as a cookie).
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    /// Mega's file key and nonce, to decrypt the download.
    #[serde(default)]
    pub mega: Option<mega::FileKey>,
    /// The name is only guessed from the link: the name the server gives
    /// with the file (Content-Disposition) is used when there is one.
    #[serde(default)]
    pub guessed_name: bool,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum HostError {
    #[error("the link is not supported")]
    Unsupported,
    #[error("the file or folder is gone or private")]
    NotFound,
    #[error("the host refused: {0}")]
    Refused(String),
    /// A Mega link whose key does not open its files (wrong or cut short):
    /// trying again cannot help.
    #[error("the key in the Mega link does not open its files")]
    WrongKey,
    #[error("{0}")]
    Network(String),
    #[error("cancelled")]
    Cancelled,
}

fn host_name(url: &Url) -> String {
    url.host_str()
        .unwrap_or("")
        .trim_start_matches("www.")
        .to_ascii_lowercase()
}

/// An IPv4 address on the public internet: not this computer, the local
/// network, a carrier's shared space, multicast, or a reserved range.
fn is_public_ipv4(ip: std::net::Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(a == 0                                    // "this network", 0.0.0.0/8
        || a == 10                              // private
        || a == 127                             // loopback
        || (a == 100 && (64..128).contains(&b)) // carrier-grade NAT, 100.64/10
        || (a == 169 && b == 254)               // link-local (cloud metadata)
        || (a == 172 && (16..32).contains(&b))  // private
        || (a == 192 && b == 0 && c == 0)       // IETF protocol assignments
        || (a == 192 && b == 0 && c == 2)       // documentation
        || (a == 192 && b == 168)               // private
        || (a == 198 && (18..20).contains(&b))  // benchmarking
        || (a == 198 && b == 51 && c == 100)    // documentation
        || (a == 203 && b == 0 && c == 113)     // documentation
        || a >= 224) // multicast, reserved, broadcast
}

/// An IPv6 address on the public internet. Forms that carry an IPv4 address
/// (mapped, compatible, NAT64, 6to4, Teredo) are judged by that address.
fn is_public_ipv6(ip: std::net::Ipv6Addr) -> bool {
    let s = ip.segments();
    let v4 = |hi: u16, lo: u16| {
        let [a, b] = hi.to_be_bytes();
        let [c, d] = lo.to_be_bytes();
        std::net::Ipv4Addr::new(a, b, c, d)
    };
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return is_public_ipv4(mapped);
    }
    match s {
        // Unspecified, loopback, and the old IPv4-compatible ::a.b.c.d.
        [0, 0, 0, 0, 0, 0, _, _] => false,
        // NAT64 (64:ff9b::/96 and the local 64:ff9b:1::/48).
        [0x64, 0xff9b, 0, 0, 0, 0, hi, lo] => is_public_ipv4(v4(hi, lo)),
        [0x64, 0xff9b, 1, ..] => false,
        // 6to4: 2002:AABB:CCDD::/48 reaches AA.BB.CC.DD.
        [0x2002, hi, lo, ..] => is_public_ipv4(v4(hi, lo)),
        // Teredo: the client's address is in the last 32 bits, inverted.
        [0x2001, 0, _, _, _, _, hi, lo] => is_public_ipv4(v4(!hi, !lo)),
        // Documentation, 2001:db8::/32.
        [0x2001, 0xdb8, ..] => false,
        [first, ..] => {
            first & 0xfe00 != 0xfc00     // unique local, fc00::/7
                && first & 0xffc0 != 0xfe80 // link-local, fe80::/10
                && first & 0xffc0 != 0xfec0 // old site-local, fec0::/10
                && first & 0xff00 != 0xff00 // multicast
        }
    }
}

/// Names that only mean something on this computer or the local network.
fn is_local_name(domain: &str) -> bool {
    let name = domain.trim_end_matches('.').to_ascii_lowercase();
    const LOCAL: &[&str] = &[
        "localhost",
        "local",
        "internal",
        "intranet",
        "lan",
        "home.arpa",
    ];
    // A single label ("http://router/") is looked up on the local network.
    !name.contains('.')
        || LOCAL
            .iter()
            .any(|l| name == *l || name.ends_with(&format!(".{l}")))
}

/// Whether a URL's host is on the public internet, as far as its text
/// shows. Every way of writing an address the URL parser accepts (decimal
/// `2130706433`, hex `0x7f.1`, short `127.1`, IPv6 forms) is read as the
/// address it is. A public name that resolves to a local address is not
/// caught here.
pub fn is_public_host(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(domain)) => !is_local_name(domain),
        Some(url::Host::Ipv4(ip)) => is_public_ipv4(ip),
        Some(url::Host::Ipv6(ip)) => is_public_ipv6(ip),
        None => false,
    }
}

/// A link the app may fetch for someone else (the browser extension): an
/// `http`/`https` URL to a public host.
pub fn is_public_http_url(link: &str) -> bool {
    let Ok(url) = Url::parse(link.trim()) else {
        return false;
    };
    matches!(url.scheme(), "http" | "https") && is_public_host(&url)
}

static FILE_EXT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\.(zip|rar|7z|png|jpe?g|gif|webp|mp4|webm|mkv|mov|mp3|wav|flac|pdf|psd|clip|txt)$",
    )
    .unwrap()
});

/// Which host a link belongs to, when the app can download from it.
pub fn detect(link: &str) -> Option<Host> {
    let url = Url::parse(link).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = host_name(&url);
    let path = url.path();
    let in_domain = |d: &str| host == d || host.ends_with(&format!(".{d}"));
    if in_domain("mega.nz") || in_domain("mega.co.nz") || in_domain("mega.io") {
        return mega::parse_link(link).map(|_| Host::Mega);
    }
    if host == "drive.google.com"
        || host == "docs.google.com"
        || host == "drive.usercontent.google.com"
    {
        return (drive_file_id(&url).is_some() || drive_folder_id(&url).is_some())
            .then_some(Host::Drive);
    }
    if in_domain("dropbox.com") || host == "db.tt" {
        return Some(Host::Dropbox);
    }
    if in_domain("pixeldrain.com") {
        return pixeldrain_id(&url).map(|_| Host::Pixeldrain);
    }
    if in_domain("gofile.io") {
        return gofile_code(&url).map(|_| Host::Gofile);
    }
    if in_domain("mediafire.com") && (path.contains("/file/") || path.contains("/view/")) {
        return Some(Host::Mediafire);
    }
    if in_domain("catbox.moe") || FILE_EXT_RE.is_match(path) {
        return Some(Host::Direct);
    }
    None
}

fn drive_file_id(url: &Url) -> Option<String> {
    static FILE_RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"/file/d/([\w-]{10,})").unwrap());
    if let Some(c) = FILE_RE.captures(url.path()) {
        return Some(c[1].to_string());
    }
    let path = url.path();
    if path.starts_with("/uc") || path.starts_with("/open") || path.starts_with("/download") {
        return url
            .query_pairs()
            .find(|(k, _)| k == "id")
            .map(|(_, v)| v.into_owned())
            .filter(|v| v.len() >= 10);
    }
    None
}

fn drive_folder_id(url: &Url) -> Option<String> {
    static FOLDER_RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"/folders/([\w-]{10,})").unwrap());
    FOLDER_RE.captures(url.path()).map(|c| c[1].to_string())
}

fn pixeldrain_id(url: &Url) -> Option<(bool, String)> {
    let parts: Vec<&str> = url.path().split('/').filter(|p| !p.is_empty()).collect();
    match parts.as_slice() {
        ["u", id, ..] => Some((false, id.to_string())),
        ["l", id, ..] => Some((true, id.to_string())),
        ["api", "file", id, ..] => Some((false, id.to_string())),
        _ => None,
    }
}

fn gofile_code(url: &Url) -> Option<String> {
    let parts: Vec<&str> = url.path().split('/').filter(|p| !p.is_empty()).collect();
    match parts.as_slice() {
        ["d", code, ..] => Some(code.to_string()),
        _ => None,
    }
}

/// The file name a server offers in Content-Disposition, if any.
pub fn disposition_name(header: &str) -> Option<String> {
    static STAR: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?i)filename\*\s*=\s*(?:UTF-8|utf-8)''([^;]+)"#).unwrap());
    static PLAIN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?i)filename\s*=\s*"?([^";]+)"?"#).unwrap());
    if let Some(c) = STAR.captures(header) {
        return percent_encoding::percent_decode_str(c[1].trim())
            .decode_utf8()
            .ok()
            .map(|s| s.into_owned());
    }
    PLAIN.captures(header).map(|c| c[1].trim().to_string())
}

fn last_segment(url: &Url) -> String {
    url.path_segments()
        .and_then(|mut s| s.next_back().map(str::to_string))
        .map(|s| {
            percent_encoding::percent_decode_str(&s)
                .decode_utf8_lossy()
                .into_owned()
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "download".into())
}

async fn send(
    request: reqwest::RequestBuilder,
    cancel: &CancellationToken,
) -> Result<reqwest::Response, HostError> {
    let response = tokio::select! {
        r = request.send() => r.map_err(|e| HostError::Network(e.to_string()))?,
        _ = cancel.cancelled() => return Err(HostError::Cancelled),
    };
    match response.status().as_u16() {
        200..=299 => Ok(response),
        404 | 410 => Err(HostError::NotFound),
        s => Err(HostError::Refused(format!("HTTP {s}"))),
    }
}

async fn text(
    request: reqwest::RequestBuilder,
    cancel: &CancellationToken,
) -> Result<String, HostError> {
    let response = send(request, cancel).await?;
    tokio::select! {
        r = response.text() => r.map_err(|e| HostError::Network(e.to_string())),
        _ = cancel.cancelled() => Err(HostError::Cancelled),
    }
}

async fn json(
    request: reqwest::RequestBuilder,
    cancel: &CancellationToken,
) -> Result<serde_json::Value, HostError> {
    let body = text(request, cancel).await?;
    serde_json::from_str(&body).map_err(|_| HostError::Refused("unexpected answer".into()))
}

/// The files behind a share link.
pub async fn resolve(
    http: &reqwest::Client,
    link: &str,
    cancel: &CancellationToken,
) -> Result<Vec<HostFile>, HostError> {
    let host = detect(link).ok_or(HostError::Unsupported)?;
    let url = Url::parse(link).map_err(|_| HostError::Unsupported)?;
    match host {
        Host::Mega => mega::resolve(http, link, cancel).await,
        Host::Drive => drive(http, &url, cancel).await,
        Host::Dropbox => Ok(vec![dropbox(&url)]),
        Host::Pixeldrain => pixeldrain(http, &url, cancel).await,
        Host::Gofile => gofile(http, &url, cancel).await,
        Host::Mediafire => mediafire(http, &url, cancel).await,
        Host::Direct => Ok(vec![HostFile {
            name: last_segment(&url),
            url: link.to_string(),
            size: None,
            folder: String::new(),
            headers: vec![],
            mega: None,
            guessed_name: false,
        }]),
    }
}

/// `dl=1` makes Dropbox send the file itself (a folder comes as a ZIP).
fn dropbox(url: &Url) -> HostFile {
    let mut direct = url.clone();
    let pairs: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(k, _)| k != "dl" && k != "raw")
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    {
        let mut q = direct.query_pairs_mut();
        q.clear();
        for (k, v) in &pairs {
            q.append_pair(k, v);
        }
        q.append_pair("dl", "1");
    }
    let is_folder = url.path().contains("/fo/") || url.path().starts_with("/sh/");
    // A folder link ends in an id, not a name ("/scl/fo/x/ANWbAG8R..."):
    // the folder's zip is named from Dropbox's answer instead
    // ("Process Videos.zip"), with the id only when there is none.
    let name = if is_folder {
        format!("{}.zip", last_segment(url))
    } else {
        last_segment(url)
    };
    HostFile {
        name,
        url: direct.to_string(),
        size: None,
        folder: String::new(),
        headers: vec![],
        mega: None,
        guessed_name: is_folder,
    }
}

async fn pixeldrain(
    http: &reqwest::Client,
    url: &Url,
    cancel: &CancellationToken,
) -> Result<Vec<HostFile>, HostError> {
    let (is_list, id) = pixeldrain_id(url).ok_or(HostError::Unsupported)?;
    let file = |id: &str, name: &str, size: Option<u64>| HostFile {
        name: name.to_string(),
        url: format!("https://pixeldrain.com/api/file/{id}?download"),
        size,
        folder: String::new(),
        headers: vec![],
        mega: None,
        guessed_name: false,
    };
    if is_list {
        let v = json(
            http.get(format!("https://pixeldrain.com/api/list/{id}")),
            cancel,
        )
        .await?;
        let files = v["files"].as_array().cloned().unwrap_or_default();
        return Ok(files
            .iter()
            .filter_map(|f| {
                let id = f["id"].as_str()?;
                Some(file(
                    id,
                    f["name"].as_str().unwrap_or(id),
                    f["size"].as_u64(),
                ))
            })
            .collect());
    }
    let info = json(
        http.get(format!("https://pixeldrain.com/api/file/{id}/info")),
        cancel,
    )
    .await?;
    Ok(vec![file(
        &id,
        info["name"].as_str().unwrap_or(&id),
        info["size"].as_u64(),
    )])
}

async fn drive(
    http: &reqwest::Client,
    url: &Url,
    cancel: &CancellationToken,
) -> Result<Vec<HostFile>, HostError> {
    if let Some(id) = drive_file_id(url) {
        return Ok(vec![drive_file(&id, None, "")]);
    }
    let folder = drive_folder_id(url).ok_or(HostError::Unsupported)?;
    let mut out = Vec::new();
    let mut queue = vec![(folder, String::new(), 0u8)];
    while let Some((id, path, depth)) = queue.pop() {
        let html = text(
            http.get(format!(
                "https://drive.google.com/embeddedfolderview?id={id}"
            )),
            cancel,
        )
        .await?;
        for entry in drive_folder_entries(&html) {
            match entry {
                DriveEntry::File { id, name } => out.push(drive_file(&id, Some(name), &path)),
                DriveEntry::Folder { id, name } if depth < 4 => {
                    let sub = if path.is_empty() {
                        name
                    } else {
                        format!("{path}/{name}")
                    };
                    queue.push((id, sub, depth + 1));
                }
                DriveEntry::Folder { .. } => {}
            }
            if out.len() >= 2000 {
                return Ok(out);
            }
        }
    }
    Ok(out)
}

fn drive_file(id: &str, name: Option<String>, folder: &str) -> HostFile {
    HostFile {
        // Named from the server's answer when the listing did not say.
        name: name.unwrap_or_default(),
        // confirm=t skips the "cannot scan for viruses" page of large files.
        url: format!(
            "https://drive.usercontent.google.com/download?id={id}&export=download&confirm=t"
        ),
        size: None,
        folder: folder.to_string(),
        headers: vec![],
        mega: None,
        guessed_name: false,
    }
}

#[derive(Debug, PartialEq)]
enum DriveEntry {
    File { id: String, name: String },
    Folder { id: String, name: String },
}

/// Entries of Drive's embedded folder view.
fn drive_folder_entries(html: &str) -> Vec<DriveEntry> {
    static ENTRY_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r#"(?s)<a href="https://drive\.google\.com/(file/d|drive/folders)/([\w-]+)[^"]*".*?<div class="flip-entry-title">([^<]*)</div>"#,
        )
        .unwrap()
    });
    ENTRY_RE
        .captures_iter(html)
        .map(|c| {
            let name = html_unescape(c[3].trim());
            let id = c[2].to_string();
            if &c[1] == "file/d" {
                DriveEntry::File { id, name }
            } else {
                DriveEntry::Folder { id, name }
            }
        })
        .collect()
}

fn html_unescape(s: &str) -> String {
    crate::pawchive::normalize::decode_entities(s)
}

async fn gofile(
    http: &reqwest::Client,
    url: &Url,
    cancel: &CancellationToken,
) -> Result<Vec<HostFile>, HostError> {
    let code = gofile_code(url).ok_or(HostError::Unsupported)?;
    // A guest account, as the website itself makes for every visitor.
    let account = json(http.post("https://api.gofile.io/accounts"), cancel).await?;
    let token = account["data"]["token"]
        .as_str()
        .ok_or_else(|| HostError::Refused("no guest account".into()))?
        .to_string();
    // The website token that GoFile's own page sends along.
    let script = text(http.get("https://gofile.io/dist/js/global.js"), cancel)
        .await
        .unwrap_or_default();
    static WT_RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"wt\s*[:=]\s*"([^"]+)""#).unwrap());
    let wt = WT_RE
        .captures(&script)
        .map(|c| c[1].to_string())
        .unwrap_or_else(|| "4fd6sg89d7s6".into());
    let mut out = Vec::new();
    let mut queue = vec![(code, String::new(), 0u8)];
    while let Some((id, path, depth)) = queue.pop() {
        let v = json(
            http.get(format!("https://api.gofile.io/contents/{id}?wt={wt}"))
                .bearer_auth(&token),
            cancel,
        )
        .await?;
        if v["status"].as_str() != Some("ok") {
            return Err(match v["status"].as_str() {
                Some("error-notFound") => HostError::NotFound,
                Some(other) => HostError::Refused(other.to_string()),
                None => HostError::Refused("unexpected answer".into()),
            });
        }
        let data = &v["data"];
        let children = data["children"].as_object().cloned().unwrap_or_default();
        if children.is_empty() && data["type"] == "file" {
            children_push(&mut out, data, &path, &token);
        }
        for (_, child) in children {
            match child["type"].as_str() {
                Some("file") => children_push(&mut out, &child, &path, &token),
                Some("folder") if depth < 4 => {
                    let name = child["name"].as_str().unwrap_or("folder");
                    let sub = if path.is_empty() {
                        name.to_string()
                    } else {
                        format!("{path}/{name}")
                    };
                    if let Some(id) = child["id"].as_str() {
                        queue.push((id.to_string(), sub, depth + 1));
                    }
                }
                _ => {}
            }
        }
    }
    Ok(out)
}

fn children_push(out: &mut Vec<HostFile>, f: &serde_json::Value, path: &str, token: &str) {
    if let Some(link) = f["link"].as_str() {
        out.push(HostFile {
            name: f["name"].as_str().unwrap_or("file").to_string(),
            url: link.to_string(),
            size: f["size"].as_u64(),
            folder: path.to_string(),
            headers: vec![("Cookie".into(), format!("accountToken={token}"))],
            mega: None,
            guessed_name: false,
        });
    }
}

async fn mediafire(
    http: &reqwest::Client,
    url: &Url,
    cancel: &CancellationToken,
) -> Result<Vec<HostFile>, HostError> {
    let html = text(http.get(url.as_str()), cancel).await?;
    static BUTTON_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?s)id="downloadButton"[^>]*href="(https://download[^"]+)""#).unwrap()
    });
    static BUTTON_RE2: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"href="(https://download\d*\.mediafire\.com/[^"]+)""#).unwrap()
    });
    let link = BUTTON_RE
        .captures(&html)
        .or_else(|| BUTTON_RE2.captures(&html))
        .map(|c| html_unescape(&c[1]))
        .ok_or(HostError::NotFound)?;
    // The download address writes spaces as '+' ("C.+Valley+1.1.zip"): a
    // guess only, the name MediaFire gives with the file comes first.
    let name = Url::parse(&link)
        .map(|u| last_segment(&u).replace('+', " "))
        .unwrap_or_else(|_| "download".into());
    Ok(vec![HostFile {
        name,
        url: link,
        size: None,
        folder: String::new(),
        headers: vec![],
        mega: None,
        guessed_name: true,
    }])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_supported_hosts() {
        assert_eq!(
            detect("https://mega.nz/file/AbCd1234#kkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkk"),
            Some(Host::Mega)
        );
        assert_eq!(
            detect("https://mega.nz/folder/AbCd1234#kkkkkkkkkkkkkkkkkkkkkk"),
            Some(Host::Mega)
        );
        assert_eq!(
            detect("https://drive.google.com/file/d/1AbCdEfGhIjK/view?usp=sharing"),
            Some(Host::Drive)
        );
        assert_eq!(
            detect("https://drive.google.com/drive/folders/1AbCdEfGhIjK"),
            Some(Host::Drive)
        );
        assert_eq!(
            detect("https://docs.google.com/document/d/1AbCdEfGhIjK"),
            None
        );
        assert_eq!(
            detect("https://www.dropbox.com/scl/fi/x/a.zip?rlkey=y&dl=0"),
            Some(Host::Dropbox)
        );
        assert_eq!(
            detect("https://pixeldrain.com/u/aBc123"),
            Some(Host::Pixeldrain)
        );
        assert_eq!(
            detect("https://pixeldrain.com/l/aBc123"),
            Some(Host::Pixeldrain)
        );
        assert_eq!(detect("https://gofile.io/d/AbC123"), Some(Host::Gofile));
        assert_eq!(
            detect("https://www.mediafire.com/file/abc/pack.zip/file"),
            Some(Host::Mediafire)
        );
        assert_eq!(
            detect("https://files.catbox.moe/abc.png"),
            Some(Host::Direct)
        );
        assert_eq!(detect("https://twitter.com/someone"), None);
        assert_eq!(detect("file:///etc/passwd.txt"), None);
    }

    /// Every way of writing a local address is refused; public ones pass.
    #[test]
    fn public_links_only() {
        let local = [
            "http://127.0.0.1/secret.zip",
            "http://127.1/a.zip",
            "http://2130706433/a.zip",
            "http://0x7f000001/a.zip",
            "http://0x7f.0.0.1/a.zip",
            "http://0177.0.0.1/a.zip",
            "http://017700000001/a.zip",
            "http://0/a.zip",
            "http://0.0.0.0/a.zip",
            "http://0.1.2.3/a.zip",
            "http://10.0.0.5/a.zip",
            "http://172.16.0.1/a.zip",
            "http://172.31.255.255/a.zip",
            "http://192.168.1.1/a.zip",
            "http://169.254.169.254/latest.txt",
            "http://100.64.0.1/a.zip",
            "http://100.127.255.254/a.zip",
            "http://192.0.0.8/a.zip",
            "http://198.18.0.1/a.zip",
            "http://224.0.0.1/a.zip",
            "http://255.255.255.255/a.zip",
            "http://[::1]/a.zip",
            "http://[::]/a.zip",
            "http://[0:0:0:0:0:0:0:1]/a.zip",
            "http://[::ffff:127.0.0.1]/a.zip",
            "http://[::ffff:7f00:1]/a.zip",
            "http://[::ffff:192.168.0.1]/a.zip",
            "http://[::127.0.0.1]/a.zip",
            "http://[64:ff9b::7f00:1]/a.zip",
            "http://[64:ff9b::a9fe:a9fe]/a.zip",
            "http://[2002:7f00:1::]/a.zip",
            "http://[2002:c0a8:101::1]/a.zip",
            "http://[2001:0:4136:e378:8000:63bf:80ff:fffe]/a.zip",
            "http://[fc00::1]/a.zip",
            "http://[fd12:3456::1]/a.zip",
            "http://[fe80::1]/a.zip",
            "http://[fec0::1]/a.zip",
            "http://[ff02::1]/a.zip",
            "http://[2001:db8::1]/a.zip",
            "http://localhost/secret.zip",
            "http://LOCALHOST./a.zip",
            "http://localhost:8080/a.zip",
            "http://a.b.localhost/a.zip",
            "http://router/a.zip",
            "http://router./a.zip",
            "http://nas.local/a.zip",
            "http://db.internal/a.zip",
            "http://box.lan/a.zip",
            "http://printer.home.arpa/a.zip",
            "http://user:pw@127.0.0.1/a.zip",
            "http://example.com@127.0.0.1/a.zip",
            "http://%31%32%37.0.0.1/a.zip",
            "http://１２７.0.0.1/a.zip",
            "file:///etc/passwd.txt",
            "ftp://example.com/a.zip",
            "javascript:alert(1)//a.zip",
            "data:text/plain,a.zip",
            "not a url",
            "",
        ];
        for link in local {
            assert!(!is_public_http_url(link), "{link}");
        }
        let public = [
            "https://example.com/pack.zip",
            "https://files.catbox.moe/abc.png",
            "http://93.184.216.34/a.zip",
            "http://8.8.8.8/a.zip",
            "http://100.63.255.255/a.zip",
            "http://100.128.0.1/a.zip",
            "http://172.15.0.1/a.zip",
            "http://172.32.0.1/a.zip",
            "http://[2606:4700::1111]/a.zip",
            "http://[::ffff:8.8.8.8]/a.zip",
            "http://[64:ff9b::808:808]/a.zip",
            "http://[2002:808:808::1]/a.zip",
            "https://example.com./a.zip",
            "  https://example.com/a.zip  ",
            "https://xn--bcher-kva.example/a.zip",
        ];
        for link in public {
            assert!(is_public_http_url(link), "{link}");
        }
    }

    #[test]
    fn makes_dropbox_links_direct() {
        let f = dropbox(
            &Url::parse("https://www.dropbox.com/scl/fi/abc/pack.zip?rlkey=k&dl=0").unwrap(),
        );
        assert_eq!(
            f.url,
            "https://www.dropbox.com/scl/fi/abc/pack.zip?rlkey=k&dl=1"
        );
        assert_eq!(f.name, "pack.zip");
        // Named from the server's answer, not the id the link ends in.
        let folder = dropbox(
            &Url::parse("https://www.dropbox.com/scl/fo/3b4l2/ANWbAG8RyBLPwlfB2xh4LA0?rlkey=k")
                .unwrap(),
        );
        assert_eq!(folder.name, "ANWbAG8RyBLPwlfB2xh4LA0.zip");
        assert!(folder.guessed_name);
        assert!(!f.guessed_name);
    }

    #[test]
    fn reads_drive_ids_and_folder_views() {
        let u = Url::parse("https://drive.google.com/uc?id=1AbCdEfGhIjK&export=download").unwrap();
        assert_eq!(drive_file_id(&u).as_deref(), Some("1AbCdEfGhIjK"));
        let html = r#"<div class="flip-entry"><a href="https://drive.google.com/file/d/1FileIdAAAA/view?usp=drive_web" target="_blank"><div class="flip-entry-title">a &amp; b.png</div></a></div>
            <div class="flip-entry"><a href="https://drive.google.com/drive/folders/1FolderIdBB" target="_blank"><div class="flip-entry-title">Sub</div></a></div>"#;
        assert_eq!(
            drive_folder_entries(html),
            [
                DriveEntry::File {
                    id: "1FileIdAAAA".into(),
                    name: "a & b.png".into()
                },
                DriveEntry::Folder {
                    id: "1FolderIdBB".into(),
                    name: "Sub".into()
                },
            ]
        );
    }

    #[test]
    fn reads_disposition_names() {
        assert_eq!(
            disposition_name(r#"attachment; filename="a b.zip""#).as_deref(),
            Some("a b.zip")
        );
        assert_eq!(
            disposition_name("attachment; filename=\"x\"; filename*=UTF-8''%E7%8C%AB.png")
                .as_deref(),
            Some("\u{732b}.png")
        );
    }
}
