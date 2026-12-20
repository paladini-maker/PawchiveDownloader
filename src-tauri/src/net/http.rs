//! The HTTP client. Pawchive's file servers reject browser user agents coming
//! from programs that are not browsers, and the site asks automated clients to
//! identify themselves, so every request carries the app's own user agent.

use std::time::Duration;

use serde::{Deserialize, Serialize};

pub const CONTACT: &str = "izeno.contact@gmail.com";

pub fn user_agent() -> String {
    format!(
        "PawchiveDownloader/{} (+mailto:{CONTACT})",
        env!("CARGO_PKG_VERSION")
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ProxyMode {
    /// Use the system's proxy settings (environment variables).
    #[default]
    System,
    /// Connect directly, ignoring any system proxy.
    None,
    /// The proxy URL in the settings (http://, https://, socks5://, socks5h://).
    Custom,
    /// Tor's SOCKS port on this computer (socks5h://127.0.0.1:9050).
    Tor,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ProxySettings {
    pub mode: ProxyMode,
    pub url: String,
}

pub const TOR_PROXY: &str = "socks5h://127.0.0.1:9050";

/// Checks a proxy URL; returns a short reason when it is not usable.
pub fn validate_proxy_url(url: &str) -> Result<(), String> {
    let parsed = url::Url::parse(url.trim()).map_err(|_| "invalid".to_string())?;
    match parsed.scheme() {
        "http" | "https" | "socks5" | "socks5h" => {}
        _ => return Err("scheme".into()),
    }
    if parsed.host_str().unwrap_or("").is_empty() {
        return Err("host".into());
    }
    Ok(())
}

/// The client while the proxy settings cannot be used: every request goes to
/// a proxy that cannot exist (port 0) and fails at once, so nothing is sent
/// past the proxy the user chose.
pub fn blocked_client() -> reqwest::Client {
    base_builder()
        .proxy(reqwest::Proxy::all("http://127.0.0.1:0").expect("a valid proxy address"))
        .build()
        .expect("a client without settings to fail on")
}

/// Redirects followed before a request fails.
const MAX_REDIRECTS: usize = 8;

/// Whether a redirect may be followed: a public server cannot send the app
/// to this computer or the local network (a link in a post that bounces to
/// the router, say). Going from a local address to another is left alone,
/// as for a server on the user's own network.
fn redirect_allowed(from: &url::Url, to: &url::Url) -> bool {
    !crate::hosts::is_public_host(from) || crate::hosts::is_public_host(to)
}

fn redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        // The first URL is the one asked for, not a redirect.
        if attempt.previous().len() > MAX_REDIRECTS {
            return attempt.error("too many redirects");
        }
        let allowed = attempt
            .previous()
            .last()
            .is_none_or(|from| redirect_allowed(from, attempt.url()));
        if allowed {
            attempt.follow()
        } else {
            attempt.error("redirected from a public server to a local address")
        }
    })
}

fn base_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .user_agent(user_agent())
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(90))
        .pool_idle_timeout(Duration::from_secs(60))
        .redirect(redirect_policy())
        .https_only(false)
}

pub fn build_client(proxy: &ProxySettings) -> Result<reqwest::Client, String> {
    let mut builder = base_builder();
    match proxy.mode {
        ProxyMode::System => {}
        ProxyMode::None => builder = builder.no_proxy(),
        ProxyMode::Tor => {
            builder = builder.proxy(reqwest::Proxy::all(TOR_PROXY).map_err(|e| e.to_string())?);
        }
        ProxyMode::Custom => {
            validate_proxy_url(&proxy.url)?;
            builder =
                builder.proxy(reqwest::Proxy::all(proxy.url.trim()).map_err(|e| e.to_string())?);
        }
    }
    builder.build().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_blocked_client_sends_nothing() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        assert!(blocked_client().get(&url).send().await.is_err());
        assert!(listener.accept().is_err(), "the request reached the server");
    }

    #[test]
    fn public_servers_cannot_redirect_to_local_ones() {
        let url = |s: &str| url::Url::parse(s).unwrap();
        let public = url("https://files.example.com/a.zip");
        for local in [
            "http://127.0.0.1/admin",
            "http://localhost:8080/",
            "http://192.168.1.1/reboot",
            "http://169.254.169.254/latest/meta-data/",
            "http://[::1]/",
            "http://router/",
        ] {
            assert!(!redirect_allowed(&public, &url(local)), "{local}");
        }
        assert!(redirect_allowed(
            &public,
            &url("https://cdn.example.net/a.zip")
        ));
        // A server on the user's own network may still redirect within it.
        assert!(redirect_allowed(
            &url("http://127.0.0.1:9/a"),
            &url("http://127.0.0.1:9/b")
        ));
        assert!(redirect_allowed(
            &url("http://192.168.1.5/a"),
            &url("https://example.com/b")
        ));
    }

    #[tokio::test]
    async fn follows_redirects_up_to_a_limit() {
        use wiremock::matchers::path;
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        for i in 0..12 {
            Mock::given(path(format!("/r{i}")))
                .respond_with(
                    ResponseTemplate::new(302).insert_header("Location", format!("/r{}", i + 1)),
                )
                .mount(&server)
                .await;
        }
        Mock::given(path("/r12"))
            .respond_with(ResponseTemplate::new(200).set_body_string("end"))
            .mount(&server)
            .await;
        let client = build_client(&ProxySettings {
            mode: ProxyMode::None,
            ..Default::default()
        })
        .unwrap();
        let near = client
            .get(format!("{}/r5", server.uri()))
            .send()
            .await
            .unwrap();
        assert_eq!(
            near.text().await.unwrap(),
            "end",
            "7 redirects are followed"
        );
        let far = client.get(format!("{}/r0", server.uri())).send().await;
        assert!(far.unwrap_err().is_redirect(), "12 are too many");
    }

    #[test]
    fn identifies_itself() {
        assert!(user_agent().starts_with("PawchiveDownloader/"));
        assert!(user_agent().contains("mailto:"));
    }

    #[test]
    fn validates_proxies() {
        assert!(validate_proxy_url("socks5h://127.0.0.1:9050").is_ok());
        assert!(validate_proxy_url("http://proxy:8080").is_ok());
        assert_eq!(validate_proxy_url("ftp://x"), Err("scheme".into()));
        assert_eq!(validate_proxy_url("nope"), Err("invalid".into()));
        for mode in [ProxyMode::System, ProxyMode::None, ProxyMode::Tor] {
            assert!(build_client(&ProxySettings {
                mode,
                url: String::new()
            })
            .is_ok());
        }
        assert!(build_client(&ProxySettings {
            mode: ProxyMode::Custom,
            url: "bad".into()
        })
        .is_err());
    }
}
