//! Native Patreon JSON:API provider.
//!
//! This adapter borrows the endpoint/relationship mapping ideas documented by
//! patreon-dl, but returns Pawchive's own Post/Creator models. File transfers
//! are deliberately left to Pawchive's job engine; the session cookie is only
//! attached to Patreon page/API requests and never to media CDN downloads.

use std::sync::Arc;
use std::time::Duration;

use parking_lot::RwLock;
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::net::limiter::SiteLimiter;
use crate::pawchive::normalize::{category_of, extension_of};
use crate::pawchive::types::{Creator, FileRole, Post, PostFile};

const ORIGIN: &str = "https://www.patreon.com";
const API: &str = "https://www.patreon.com/api";
const MAX_RESPONSE: usize = 32 * 1024 * 1024;
const PAGE_SIZE: usize = 50;
const INCLUDE: &str = "campaign,access_rules,access_rules.tier,attachments_media,audio,audio_preview,images,media,poll,post_file,user,user_defined_tags";

#[derive(Debug, Clone)]
pub struct PatreonImport {
    pub creator: Option<Creator>,
    pub posts: Vec<Post>,
}

#[derive(Debug, Clone)]
enum Target {
    Post { post_id: String, creator_hint: String },
    Creator { page_url: String, creator_hint: String },
    Collection { page_url: String, collection_id: String },
}

pub struct PatreonClient {
    http: RwLock<reqwest::Client>,
    limiter: Arc<SiteLimiter>,
    cookie: RwLock<Option<String>>,
}

impl PatreonClient {
    pub fn new(http: reqwest::Client, limiter: Arc<SiteLimiter>) -> Self {
        Self {
            http: RwLock::new(http),
            limiter,
            cookie: RwLock::new(None),
        }
    }

    pub fn set_http(&self, http: reqwest::Client) {
        *self.http.write() = http;
    }

    pub fn set_cookie(&self, value: Option<String>) -> Result<(), String> {
        let mut cookie = value.unwrap_or_default().trim().to_string();
        if cookie.get(..7).is_some_and(|prefix| prefix.eq_ignore_ascii_case("cookie:")) {
            cookie = cookie[7..].trim().to_string();
        }
        if cookie.len() > 16 * 1024 || cookie.chars().any(char::is_control) {
            return Err("The Patreon cookie is invalid or too long.".into());
        }
        *self.cookie.write() = (!cookie.is_empty()).then_some(cookie);
        Ok(())
    }

    pub fn is_configured(&self) -> bool {
        self.cookie.read().is_some()
    }

    fn http(&self) -> reqwest::Client {
        self.http.read().clone()
    }

    async fn text(
        &self,
        url: &str,
        accept: &str,
        referer: Option<&str>,
        cancel: &CancellationToken,
    ) -> Result<String, String> {
        let parsed = Url::parse(url).map_err(|_| "Invalid Patreon URL.".to_string())?;
        if parsed.scheme() != "https"
            || parsed.port_or_known_default() != Some(443)
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || !is_patreon_host(parsed.host_str().unwrap_or(""))
        {
            return Err("Patreon requests must use the official HTTPS website.".into());
        }

        for attempt in 0..5 {
            if cancel.is_cancelled() {
                return Err("Cancelled.".into());
            }

            let permit = self
                .limiter
                .acquire(url, cancel)
                .await
                .map_err(|_| "Cancelled.".to_string())?;
            let cookie = self.cookie.read().clone();
            let mut request = self
                .http()
                .get(url)
                .header(reqwest::header::ACCEPT, accept)
                .timeout(Duration::from_secs(60));
            if let Some(referer) = referer {
                request = request.header(reqwest::header::REFERER, referer);
            }
            if let Some(cookie) = cookie {
                request = request.header(reqwest::header::COOKIE, cookie);
            }

            let response = tokio::select! {
                result = request.send() => result.map_err(|e| format!("Patreon request failed: {}", crate::pawchive::client::describe(&e)))?,
                _ = cancel.cancelled() => return Err("Cancelled.".into()),
            };

            // Cookies are never accepted for redirected destinations. Reqwest
            // strips sensitive headers on cross-origin redirects; this check
            // also rejects the response if the final destination is not Patreon.
            if response.url().scheme() != "https"
                || response.url().port_or_known_default() != Some(443)
                || !is_patreon_host(response.url().host_str().unwrap_or(""))
            {
                return Err("Patreon redirected outside its own website; request refused.".into());
            }

            let status = response.status().as_u16();
            let retry_after = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
            let cooldown = self.limiter.note(url, status, retry_after.as_deref());

            if response.status().is_success() {
                if response.content_length().is_some_and(|n| n > MAX_RESPONSE as u64) {
                    return Err("Patreon returned an unexpectedly large response.".into());
                }
                let mut response = response;
                let mut bytes = Vec::new();
                loop {
                    let chunk = tokio::select! {
                        result = response.chunk() => result.map_err(|e| format!("Could not read Patreon response: {}", crate::pawchive::client::describe(&e)))?,
                        _ = cancel.cancelled() => return Err("Cancelled.".into()),
                    };
                    let Some(chunk) = chunk else {
                        break;
                    };
                    if bytes.len().saturating_add(chunk.len()) > MAX_RESPONSE {
                        return Err("Patreon returned an unexpectedly large response.".into());
                    }
                    bytes.extend_from_slice(&chunk);
                }
                drop(permit);
                return String::from_utf8(bytes)
                    .map_err(|_| "Patreon returned a response that was not UTF-8.".into());
            }

            drop(permit);
            if matches!(status, 429 | 503) && attempt < 4 {
                let _ = cooldown;
                self.limiter
                    .wait_for_site(url, cancel)
                    .await
                    .map_err(|_| "Cancelled.".to_string())?;
                continue;
            }
            return Err(match status {
                401 | 403 => "Patreon denied the request. Check the session cookie and your account access.".into(),
                404 => "The Patreon post, creator, or collection was not found.".into(),
                429 => "Patreon is rate-limiting requests. Try again later.".into(),
                _ => format!("Patreon returned HTTP {status}."),
            });
        }

        Err("Patreon is temporarily rate-limiting requests. Try again later.".into())
    }

    async fn json(
        &self,
        url: &str,
        referer: Option<&str>,
        cancel: &CancellationToken,
    ) -> Result<Value, String> {
        let body = self
            .text(
                url,
                "application/vnd.api+json, application/json;q=0.9, */*;q=0.8",
                referer,
                cancel,
            )
            .await?;
        serde_json::from_str(&body).map_err(|_| "Patreon returned invalid JSON:API data.".into())
    }

    async fn bootstrap(
        &self,
        page_url: &str,
        cancel: &CancellationToken,
    ) -> Result<Value, String> {
        let html = self
            .text(
                page_url,
                "text/html,application/xhtml+xml;q=0.9,*/*;q=0.8",
                None,
                cancel,
            )
            .await?;
        extract_bootstrap(&html)
            .ok_or_else(|| "Could not read Patreon page data. Open a creator or post page and check the session cookie.".into())
    }

    pub async fn import_url(
        &self,
        input: &str,
        cancel: &CancellationToken,
    ) -> Result<PatreonImport, String> {
        match parse_target(input)? {
            Target::Post { post_id, creator_hint } => {
                let page_url = format!("{ORIGIN}/posts/{post_id}");
                let payload = self.fetch_post_payload(&post_id, &page_url, cancel).await?;
                let (post, creator) = self.normalize_post_payload(&payload, &creator_hint)?;
                Ok(PatreonImport {
                    creator,
                    posts: vec![post],
                })
            }
            Target::Creator { page_url, creator_hint } => {
                self.import_creator(&page_url, &creator_hint, None, cancel).await
            }
            Target::Collection { page_url, collection_id } => {
                self.import_creator(&page_url, "", Some(&collection_id), cancel).await
            }
        }
    }

    async fn import_creator(
        &self,
        page_url: &str,
        creator_hint: &str,
        collection_id: Option<&str>,
        cancel: &CancellationToken,
    ) -> Result<PatreonImport, String> {
        let bootstrap = self.bootstrap(page_url, cancel).await?;
        let campaign = campaign_data(&bootstrap);
        let campaign_id = campaign
            .and_then(|c| c.get("id"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let campaign_attrs = campaign.and_then(|c| c.get("attributes"));
        let vanity = campaign_attrs
            .and_then(|a| a.get("vanity"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(creator_hint)
            .to_string();
        let creator_name = campaign_attrs
            .and_then(|a| a.get("name"))
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(if vanity.is_empty() { "Patreon creator" } else { &vanity })
            .to_string();
        let current_user_id = bootstrap
            .pointer("/commonBootstrap/currentUser/data/id")
            .and_then(Value::as_str)
            .map(str::to_owned);

        if collection_id.is_none() && campaign_id.is_empty() {
            return Err("Patreon did not expose a campaign for this creator page.".into());
        }

        let mut next = Some(build_posts_url(
            &campaign_id,
            collection_id,
            current_user_id.as_deref(),
        )?);
        let mut seen_next = std::collections::HashSet::new();
        let mut seen_posts = std::collections::HashSet::new();
        let mut posts = Vec::new();
        let mut page_count = 0usize;

        while let Some(url) = next.take() {
            if !seen_next.insert(url.clone()) {
                break;
            }
            let value = self.json(&url, Some(page_url), cancel).await?;
            let data = value
                .get("data")
                .and_then(Value::as_array)
                .ok_or_else(|| "Patreon returned an unexpected posts list.".to_string())?;
            let included = value
                .get("included")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();

            for item in data {
                if let Some(post) = self.normalize_post(item, &included, &vanity)? {
                    if seen_posts.insert(post.id.clone()) {
                        posts.push(post);
                    }
                }
            }

            page_count += 1;
            if page_count >= 200 {
                break;
            }
            next = value
                .pointer("/links/next")
                .and_then(Value::as_str)
                .filter(|v| !v.is_empty())
                .map(str::to_owned);
            if let Some(next_url) = &next {
                let parsed = Url::parse(next_url)
                    .map_err(|_| "Patreon returned an invalid pagination link.".to_string())?;
                if parsed.scheme() != "https" || !is_patreon_host(parsed.host_str().unwrap_or("")) {
                    return Err("Patreon returned a pagination link outside its own website; request refused.".into());
                }
            }
        }

        let id = if vanity.is_empty() { campaign_id } else { vanity.clone() };
        let creator = Creator {
            id,
            service: "patreon".into(),
            name: creator_name,
            public_id: (!vanity.is_empty()).then_some(vanity.clone()),
            url: if vanity.chars().all(|c| c.is_ascii_digit()) {
                format!("{ORIGIN}/user/posts?u={}", encode_path(&vanity))
            } else {
                format!("{ORIGIN}/{}/posts", encode_path(&vanity))
            },
            icon_url: String::new(),
            banner_url: String::new(),
            updated: None,
            post_count: Some(posts.len() as u64),
        };

        Ok(PatreonImport {
            creator: Some(creator),
            posts,
        })
    }

    pub async fn get_post(
        &self,
        creator_id: &str,
        post_id: &str,
        cancel: &CancellationToken,
    ) -> Result<Post, String> {
        let referer = format!("{ORIGIN}/{}/posts", encode_path(creator_id));
        let payload = self.fetch_post_payload(post_id, &referer, cancel).await?;
        let (post, _) = self.normalize_post_payload(&payload, creator_id)?;
        Ok(post)
    }

    pub async fn get_creator(
        &self,
        creator_id: &str,
        cancel: &CancellationToken,
    ) -> Result<Creator, String> {
        let page_url = if creator_id.chars().all(|c| c.is_ascii_digit()) {
            format!("{ORIGIN}/user/posts?u={}", encode_path(creator_id))
        } else {
            format!("{ORIGIN}/{}/posts", encode_path(creator_id))
        };
        let bootstrap = self.bootstrap(&page_url, cancel).await?;
        let campaign = campaign_data(&bootstrap);
        let attrs = campaign.and_then(|c| c.get("attributes"));
        let vanity = attrs
            .and_then(|a| a.get("vanity"))
            .and_then(Value::as_str)
            .unwrap_or(creator_id)
            .to_string();
        let id = if vanity.is_empty() { creator_id.to_string() } else { vanity.clone() };
        Ok(Creator {
            id: id.clone(),
            service: "patreon".into(),
            name: attrs
                .and_then(|a| a.get("name"))
                .and_then(Value::as_str)
                .unwrap_or(creator_id)
                .to_string(),
            public_id: Some(id.clone()),
            url: if id.chars().all(|c| c.is_ascii_digit()) {
                page_url
            } else {
                format!("{ORIGIN}/{}/posts", encode_path(&id))
            },
            icon_url: String::new(),
            banner_url: String::new(),
            updated: None,
            post_count: attrs.and_then(|a| a.get("post_count")).and_then(Value::as_u64),
        })
    }

    async fn fetch_post_payload(
        &self,
        post_id: &str,
        referer: &str,
        cancel: &CancellationToken,
    ) -> Result<Value, String> {
        if post_id.is_empty() || !post_id.chars().all(|c| c.is_ascii_digit()) {
            return Err("Invalid Patreon post ID.".into());
        }
        let mut url = Url::parse(&format!("{API}/posts/{post_id}"))
            .map_err(|_| "Invalid Patreon API URL.".to_string())?;
        url.query_pairs_mut()
            .append_pair("include", INCLUDE)
            .append_pair("json-api-version", "1.0")
            .append_pair("json-api-use-default-includes", "false");
        self.json(url.as_str(), Some(referer), cancel).await
    }

    fn normalize_post_payload(
        &self,
        payload: &Value,
        creator_hint: &str,
    ) -> Result<(Post, Option<Creator>), String> {
        let data = payload
            .get("data")
            .filter(|v| v.is_object())
            .ok_or_else(|| "Patreon returned an unexpected post object.".to_string())?;
        let included = payload
            .get("included")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let post = self.normalize_post(data, &included, creator_hint)?
            .ok_or_else(|| "This Patreon post is not available to the signed-in account or contains no downloadable post data.".to_string())?;
        let creator = campaign_creator(data, &included, &post.creator_id);
        Ok((post, creator))
    }

    fn normalize_post(
        &self,
        data: &Value,
        included: &[Value],
        creator_hint: &str,
    ) -> Result<Option<Post>, String> {
        let attrs = data
            .get("attributes")
            .filter(|v| v.is_object())
            .ok_or_else(|| "Patreon post is missing its attributes.".to_string())?;

        // Fail closed: do not infer access from missing fields or scrape media
        // URLs from locked posts.
        if attrs.get("current_user_can_view").and_then(Value::as_bool) != Some(true) {
            return Ok(None);
        }

        let id = data.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
        if id.is_empty() {
            return Ok(None);
        }
        let campaign = relationship_object(data, "campaign", included);
        let campaign_attrs = campaign.and_then(|c| c.get("attributes"));
        let campaign_id_hint = data
            .pointer("/relationships/campaign/data/id")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let creator_id = campaign_attrs
            .and_then(|a| a.get("vanity"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .or_else(|| (!creator_hint.is_empty()).then_some(creator_hint))
            .or_else(|| (!campaign_id_hint.is_empty()).then_some(campaign_id_hint))
            .unwrap_or("patreon")
            .to_string();
        let title = attrs
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Untitled Patreon post")
            .to_string();
        let content_html = attrs
            .get("content")
            .or_else(|| attrs.get("content_html"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let mut files = Vec::new();
        let mut seen_urls = std::collections::HashSet::new();

        for relationship in ["images", "attachments_media", "audio", "media", "post_file"] {
            let Some(rel) = data.pointer(&format!("/relationships/{relationship}/data")) else {
                continue;
            };
            let refs: Vec<&Value> = match rel {
                Value::Array(items) => items.iter().collect(),
                Value::Object(_) => vec![rel],
                _ => Vec::new(),
            };
            for reference in refs {
                let media_id = reference.get("id").and_then(Value::as_str).unwrap_or_default();
                let media_type = reference.get("type").and_then(Value::as_str).unwrap_or(relationship);
                let Some(media) = included.iter().find(|entry| {
                    entry.get("id").and_then(Value::as_str) == Some(media_id)
                        && entry.get("type").and_then(Value::as_str) == Some(media_type)
                }) else {
                    continue;
                };
                let role = if relationship == "post_file" {
                    FileRole::File
                } else {
                    FileRole::Attachment
                };
                if let Some(file) = media_file(media, files.len() as u32, role) {
                    if seen_urls.insert(file.url.clone().unwrap_or_default()) {
                        files.push(file);
                    }
                }
            }
        }

        // Some post types expose the downloadable file directly in post_file.
        if let Some(post_file) = attrs.get("post_file") {
            let values: Vec<&Value> = match post_file {
                Value::Array(items) => items.iter().collect(),
                Value::Object(_) => vec![post_file],
                _ => Vec::new(),
            };
            for item in values {
                if let Some(file) = media_file(item, files.len() as u32, FileRole::File) {
                    if seen_urls.insert(file.url.clone().unwrap_or_default()) {
                        files.push(file);
                    }
                }
            }
        }

        let mut tags = Vec::new();
        if let Some(tag_data) = data.pointer("/relationships/user_defined_tags/data").and_then(Value::as_array) {
            for tag in tag_data {
                let id = tag.get("id").and_then(Value::as_str);
                if let Some(item) = included.iter().find(|v| v.get("id").and_then(Value::as_str) == id && v.get("type").and_then(Value::as_str) == Some("user_defined_tag")) {
                    if let Some(name) = item.pointer("/attributes/name").and_then(Value::as_str) {
                        if !tags.iter().any(|t: &String| t == name) {
                            tags.push(name.to_string());
                        }
                    }
                }
            }
        }

        Ok(Some(Post {
            id: id.clone(),
            service: "patreon".into(),
            creator_id: creator_id.clone(),
            title,
            content_html,
            published: attrs.get("published_at").and_then(Value::as_str).map(str::to_owned),
            added: attrs.get("created_at").and_then(Value::as_str).map(str::to_owned),
            edited: attrs.get("edited_at").and_then(Value::as_str).map(str::to_owned),
            tags,
            files,
            url: format!("{ORIGIN}/posts/{id}"),
            next_id: None,
            prev_id: None,
            incomplete: false,
            links: Vec::new(),
            passwords: Vec::new(),
        }))
    }
}

fn is_patreon_host(host: &str) -> bool {
    matches!(host.trim_end_matches('.').to_ascii_lowercase().as_str(), "patreon.com" | "www.patreon.com")
}

fn parse_target(input: &str) -> Result<Target, String> {
    let text = input.trim();
    let candidate = if text.contains("://") {
        text.to_string()
    } else {
        format!("https://{text}")
    };
    let mut url = Url::parse(&candidate).map_err(|_| "Invalid Patreon URL.".to_string())?;
    if !matches!(url.scheme(), "http" | "https")
        || url.port().is_some_and(|port| port != 443 && port != 80)
        || !url.username().is_empty()
        || url.password().is_some()
        || !is_patreon_host(url.host_str().unwrap_or(""))
    {
        return Err("Only official Patreon links are supported.".into());
    }
    url.set_scheme("https").map_err(|_| "Invalid Patreon URL.".to_string())?;
    url.set_host(Some("www.patreon.com")).map_err(|_| "Invalid Patreon URL.".to_string())?;
    let parts: Vec<String> = url.path_segments().map(|p| p.filter(|s| !s.is_empty()).map(str::to_owned).collect()).unwrap_or_default();

    if parts.first().is_some_and(|s| s == "posts") && parts.len() >= 2 {
        let slug = &parts[1];
        let post_id = slug.rsplit('-').next().filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())).unwrap_or(slug);
        if post_id.chars().all(|c| c.is_ascii_digit()) {
            return Ok(Target::Post { post_id: post_id.into(), creator_hint: String::new() });
        }
    }

    if parts.first().is_some_and(|s| s == "collection") && parts.len() >= 2 {
        return Ok(Target::Collection {
            page_url: url.to_string(),
            collection_id: parts[1].clone(),
        });
    }

    let query_user = url.query_pairs().find(|(k, _)| k == "u").map(|(_, v)| v.into_owned());
    if parts.first().is_some_and(|s| s == "user") && parts.get(1).is_some_and(|s| s == "posts") {
        let id = query_user.ok_or_else(|| "Patreon user link is missing its user ID.".to_string())?;
        return Ok(Target::Creator { page_url: url.to_string(), creator_hint: id });
    }

    let vanity = if parts.first().is_some_and(|s| s == "c" || s == "cw") {
        parts.get(1)
    } else {
        parts.first()
    }
    .filter(|s| !s.is_empty())
    .cloned()
    .unwrap_or_default();
    if !vanity.is_empty() && !["posts", "api", "login", "join", "membership"].contains(&vanity.as_str()) {
        let page_url = if parts.get(1).is_some_and(|s| s == "posts") || parts.first().is_some_and(|s| s == "c" || s == "cw") {
            url.to_string()
        } else {
            format!("{ORIGIN}/{}/posts", encode_path(&vanity))
        };
        return Ok(Target::Creator { page_url, creator_hint: vanity });
    }

    Err("This Patreon URL type is not supported yet. Use a creator, post, or collection link.".into())
}

fn extract_bootstrap(html: &str) -> Option<Value> {
    for marker in ["window.patreon", "window.__patreon"] {
        let Some(marker_at) = html.find(marker) else {
            continue;
        };
        let after = &html[marker_at + marker.len()..];
        let Some(start_rel) = after.find('{') else {
            continue;
        };
        let start = marker_at + marker.len() + start_rel;
        let bytes = html.as_bytes();
        let mut depth = 0usize;
        let mut in_string = false;
        let mut escaped = false;
        for index in start..bytes.len() {
            let b = bytes[index];
            if in_string {
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == b'"' {
                    in_string = false;
                }
                continue;
            }
            match b {
                b'"' => in_string = true,
                b'{' => depth += 1,
                b'}' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return serde_json::from_str(&html[start..=index]).ok();
                    }
                }
                _ => {}
            }
        }
    }
    None
}

fn campaign_data(bootstrap: &Value) -> Option<&Value> {
    bootstrap
        .pointer("/pageBootstrap/campaign/data")
        .filter(|v| v.is_object())
        .or_else(|| bootstrap.pointer("/pageBootstrap/collection/campaign/data").filter(|v| v.is_object()))
}

fn relationship_object<'a>(data: &'a Value, name: &str, included: &'a [Value]) -> Option<&'a Value> {
    let rel = data.pointer(&format!("/relationships/{name}/data"))?;
    let id = rel.get("id").and_then(Value::as_str)?;
    let kind = rel.get("type").and_then(Value::as_str);
    included.iter().find(|v| {
        v.get("id").and_then(Value::as_str) == Some(id)
            && kind.is_none_or(|k| v.get("type").and_then(Value::as_str) == Some(k))
    })
}

fn campaign_creator(data: &Value, included: &[Value], fallback: &str) -> Option<Creator> {
    let campaign = relationship_object(data, "campaign", included)?;
    let attrs = campaign.get("attributes")?;
    let id = attrs.get("vanity").and_then(Value::as_str).filter(|v| !v.is_empty()).unwrap_or(fallback).to_string();
    let name = attrs.get("name").and_then(Value::as_str).unwrap_or(if id.is_empty() { "Patreon creator" } else { &id }).to_string();
    Some(Creator {
        id: id.clone(),
        service: "patreon".into(),
        name,
        public_id: Some(id.clone()),
        url: if id.chars().all(|c| c.is_ascii_digit()) {
            format!("{ORIGIN}/user/posts?u={}", encode_path(&id))
        } else {
            format!("{ORIGIN}/{}/posts", encode_path(&id))
        },
        icon_url: String::new(),
        banner_url: String::new(),
        updated: None,
        post_count: attrs.get("post_count").and_then(Value::as_u64),
    })
}

fn media_file(value: &Value, index: u32, role: FileRole) -> Option<PostFile> {
    let attrs = value.get("attributes").unwrap_or(value);
    let image_urls = attrs.get("image_urls");
    let display = attrs.get("display");
    let candidates = [
        image_urls.and_then(|v| v.get("original")),
        attrs.get("download_url"),
        display.and_then(|v| v.get("url")),
        attrs.get("url"),
        image_urls.and_then(|v| v.get("default")),
    ];
    let url = candidates
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .find_map(safe_media_url)?;
    let parsed = Url::parse(&url).ok()?;
    let path_name = parsed.path_segments()?.filter(|s| !s.is_empty()).last().unwrap_or("");
    let raw_name = ["file_name", "filename", "name"]
        .into_iter()
        .find_map(|key| attrs.get(key).and_then(Value::as_str).filter(|s| !s.trim().is_empty()))
        .unwrap_or(path_name);
    let name = safe_name(raw_name, index);
    let ext = extension_of(&name);
    if ext == "m3u8" || ext == "mpd" {
        return None;
    }
    let thumbnail_url = image_urls
        .and_then(|v| v.get("thumbnail").or_else(|| v.get("default")))
        .and_then(Value::as_str)
        .and_then(safe_media_url);
    Some(PostFile {
        index,
        role,
        name,
        ext: ext.clone(),
        hash: None,
        path: value.get("id").and_then(Value::as_str).map(str::to_owned).unwrap_or_else(|| format!("patreon-file-{index}")),
        url: Some(url),
        thumbnail_url,
        preview_only: false,
        category: category_of(&ext),
    })
}

fn safe_media_url(value: &str) -> Option<String> {
    let url = Url::parse(value.trim()).ok()?;
    if url.scheme() != "https" || url.host_str().is_none() || !crate::hosts::is_public_host(&url) {
        return None;
    }
    if url.path().to_ascii_lowercase().ends_with(".m3u8") || url.path().to_ascii_lowercase().ends_with(".mpd") {
        return None;
    }
    Some(url.to_string())
}

fn safe_name(value: &str, index: u32) -> String {
    let mut name: String = value
        .chars()
        .map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c })
        .collect();
    name = name.trim().trim_matches('.').to_string();
    if name.is_empty() {
        format!("patreon-file-{index}")
    } else {
        name.chars().take(180).collect()
    }
}

fn encode_path(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect::<String>().replace('+', "%20")
}

fn build_posts_url(
    campaign_id: &str,
    collection_id: Option<&str>,
    current_user_id: Option<&str>,
) -> Result<String, String> {
    let mut url = Url::parse(&format!("{API}/posts")).map_err(|_| "Invalid Patreon API URL.".to_string())?;
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("include", INCLUDE)
            .append_pair("sort", "-published_at")
            .append_pair("page[count]", &PAGE_SIZE.to_string())
            .append_pair("json-api-version", "1.0")
            .append_pair("json-api-use-default-includes", "false");
        if let Some(id) = collection_id {
            query.append_pair("filter[collection_id]", id);
        } else {
            query.append_pair("filter[campaign_id]", campaign_id);
        }
        if let Some(user_id) = current_user_id.filter(|id| !id.is_empty()) {
            query.append_pair("filter[accessible_by_user_id]", user_id);
        }
        query.append_pair("filter[is_draft]", "false");
        query.append_pair("filter[contains_exclusive_posts]", "true");
    }
    Ok(url.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_supported_patron_pages_only() {
        assert!(matches!(parse_target("https://www.patreon.com/posts/a-title-123456").unwrap(), Target::Post { post_id, .. } if post_id == "123456"));
        assert!(matches!(parse_target("https://www.patreon.com/creator/posts").unwrap(), Target::Creator { creator_hint, .. } if creator_hint == "creator"));
        assert!(matches!(parse_target("https://www.patreon.com/collection/123").unwrap(), Target::Collection { collection_id, .. } if collection_id == "123"));
        assert!(parse_target("https://evil.example/posts/123").is_err());
        assert!(parse_target("file://www.patreon.com/posts/123").is_err());
    }

    #[test]
    fn does_not_parse_unbalanced_bootstrap_or_markers_as_json() {
        assert!(extract_bootstrap("<html>nothing</html>").is_none());
        let html = r#"<script>window.patreon = {"pageBootstrap":{"campaign":{"data":{"id":"42"}}}};</script>"#;
        assert_eq!(extract_bootstrap(html).unwrap().pointer("/pageBootstrap/campaign/data/id").and_then(Value::as_str), Some("42"));
    }

    #[test]
    fn cookie_validation_rejects_header_injection_and_accepts_header_prefix() {
        let client = PatreonClient::new(reqwest::Client::new(), SiteLimiter::new(5, Duration::ZERO));
        assert!(client.set_cookie(Some("Cookie: session_id=abc; patreon_device_id=xyz".into())).is_ok());
        assert!(client.is_configured());
        assert!(client.set_cookie(Some("session_id=abc\r\nX-Injected: yes".into())).is_err());
        assert!(client.set_cookie(None).is_ok());
        assert!(!client.is_configured());
    }

    #[test]
    fn locked_posts_are_never_imported() {
        let client = PatreonClient::new(reqwest::Client::new(), SiteLimiter::new(5, Duration::ZERO));
        let locked = serde_json::json!({
            "id": "123",
            "attributes": { "title": "Locked post", "current_user_can_view": false }
        });
        assert!(client.normalize_post(&locked, &[], "creator").unwrap().is_none());
    }

    #[test]
    fn post_files_reject_non_public_or_non_https_urls() {
        assert!(safe_media_url("https://127.0.0.1/private.png").is_none());
        assert!(safe_media_url("http://cdn.example.com/image.png").is_none());
        assert!(safe_media_url("https://cdn.example.com/image.png").is_some());
    }
}
