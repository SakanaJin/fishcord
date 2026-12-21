//! Link previews: find URLs in a message, fetch each page *safely*, read its OpenGraph tags.
//!
//! The server fetching URLs that users typed is the classic SSRF hole (a message containing
//! `http://192.168.1.1/admin` must not make *your server* talk to your LAN). Defences here:
//!   * only http/https, only a few ports, no credentials in the URL
//!   * IP-literal hosts are checked directly; domain names go through our own DNS resolver, which
//!     drops every private / loopback / link-local / reserved address (this also covers redirects)
//!   * redirects are re-checked and capped, total time and bytes are capped
//!   * the preview image is downloaded, re-encoded and stored by us, so viewers never contact
//!     the remote site (no IP leak) and nothing remote is hot-linked
use std::{
    collections::HashSet,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    sync::{Arc, OnceLock},
    time::Duration,
};

use regex::Regex;
use reqwest::{
    dns::{Addrs, Name, Resolve, Resolving},
    header, redirect, Client,
};
use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

use crate::utils::media;

const MAX_PAGE_BYTES: usize = 512 * 1024;
const MAX_IMAGE_BYTES: usize = 3 * 1024 * 1024;
const MAX_URLS_PER_MESSAGE: usize = 3;
const PREVIEW_IMAGE_SIDE: u32 = 640;
const MAX_IMAGE_INPUT_SIDE: u32 = 4096;

/// What we store (as JSON in `messages.embeds`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Embed {
    pub url: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub site_name: Option<String>,
    /// key of our own copy of the preview image (served at `/media/<key>`)
    pub image_key: Option<String>,
    pub image_width: Option<u32>,
    pub image_height: Option<u32>,
}

/// Keys of the image files an `embeds` JSON value refers to (for cleanup).
pub fn image_keys(embeds: &serde_json::Value) -> Vec<String> {
    serde_json::from_value::<Vec<Embed>>(embeds.clone())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|e| e.image_key)
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Which addresses may we talk to?
// ---------------------------------------------------------------------------------------------

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_unspecified()
        || ip.is_documentation()
        || ip.is_multicast()
        || o[0] == 0
        || (o[0] == 100 && (o[1] & 0xC0) == 64) // 100.64.0.0/10 carrier-grade NAT
        || (o[0] == 192 && o[1] == 0 && o[2] == 0) // 192.0.0.0/24
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19)) // benchmarking
        || o[0] >= 240) // reserved
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_public_v4(v4);
    }
    let s = ip.segments();
    !(ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (s[0] & 0xfe00) == 0xfc00 // fc00::/7 unique local
        || (s[0] & 0xffc0) == 0xfe80 // fe80::/10 link local
        || (s[0] == 0x2001 && s[1] == 0x0db8) // documentation
        || (s[0] == 0x0064 && s[1] == 0xff9b) // 64:ff9b::/96 NAT64 (embeds a v4 address)
        || s[0] == 0x2002 // 6to4 (embeds a v4 address)
        || s[..6].iter().all(|x| *x == 0)) // ::a.b.c.d (v4-compatible)
}

pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => is_public_v6(v6),
    }
}

/// Is this URL one we're willing to request at all?
pub fn url_allowed(u: &Url) -> bool {
    if !matches!(u.scheme(), "http" | "https") {
        return false;
    }
    if !u.username().is_empty() || u.password().is_some() {
        return false;
    }
    if !matches!(u.port(), None | Some(80) | Some(443) | Some(8080) | Some(8443)) {
        return false;
    }
    match u.host() {
        Some(url::Host::Ipv4(ip)) => is_public_v4(ip),
        Some(url::Host::Ipv6(ip)) => is_public_v6(ip),
        Some(url::Host::Domain(d)) => {
            let d = d.to_ascii_lowercase();
            !(d == "localhost" || d.ends_with(".localhost") || d.ends_with(".local") || d.ends_with(".internal"))
        }
        None => false,
    }
}

fn keep_public(addrs: Vec<SocketAddr>, allow_private: bool) -> Vec<SocketAddr> {
    addrs.into_iter().filter(|a| allow_private || is_public_ip(a.ip())).collect()
}

struct SafeResolver {
    allow_private: bool,
}

impl Resolve for SafeResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let allow = self.allow_private;
        Box::pin(async move {
            let host = name.as_str().to_string();
            let all: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0)).await?.collect();
            let ok = keep_public(all, allow);
            if ok.is_empty() {
                return Err("host resolves only to blocked addresses".into());
            }
            Ok(Box::new(ok.into_iter()) as Addrs)
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Finding URLs in message text
// ---------------------------------------------------------------------------------------------

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).unwrap())
}

/// Up to 3 distinct previewable URLs. `<https://x>` suppresses a preview, code is ignored.
pub fn extract_urls(content: &str) -> Vec<Url> {
    static CODE: OnceLock<Regex> = OnceLock::new();
    static SUPPRESSED: OnceLock<Regex> = OnceLock::new();
    static URL: OnceLock<Regex> = OnceLock::new();
    let text = re(&CODE, r"(?s)```.*?```|`[^`\n]*`").replace_all(content, " ");
    let text = re(&SUPPRESSED, r"<https?://[^>\s]*>").replace_all(&text, " ");

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for m in re(&URL, r#"https?://[^\s<>"'`]+"#).find_iter(&text) {
        let trimmed = m.as_str().trim_end_matches(['.', ',', ')', ']', '!', '?', ';', ':', '*', '_']);
        let Ok(url) = Url::parse(trimmed) else { continue };
        if !url_allowed(&url) || !seen.insert(url.to_string()) {
            continue;
        }
        out.push(url);
        if out.len() == MAX_URLS_PER_MESSAGE {
            break;
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Reading a page's metadata
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Default, PartialEq)]
pub struct Meta {
    pub title: Option<String>,
    pub description: Option<String>,
    pub site_name: Option<String>,
    pub image: Option<Url>,
}

fn clean(s: &str, max: usize) -> Option<String> {
    let decoded = html_escape::decode_html_entities(s);
    let collapsed = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        None
    } else {
        Some(collapsed.chars().take(max).collect())
    }
}

pub fn parse_meta(html: &str, base: &Url) -> Meta {
    static META: OnceLock<Regex> = OnceLock::new();
    static ATTR: OnceLock<Regex> = OnceLock::new();
    static TITLE: OnceLock<Regex> = OnceLock::new();

    let mut tags: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for tag in re(&META, r"(?is)<meta\s[^>]*>").find_iter(html) {
        let mut key = None;
        let mut content = None;
        for cap in re(&ATTR, r#"(?is)([a-zA-Z_:][-a-zA-Z0-9_:.]*)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))"#)
            .captures_iter(tag.as_str())
        {
            let name = cap[1].to_ascii_lowercase();
            let value = cap.get(2).or(cap.get(3)).or(cap.get(4)).map(|m| m.as_str().to_string());
            match name.as_str() {
                "property" | "name" if key.is_none() => key = value.map(|v| v.to_ascii_lowercase()),
                "content" => content = value,
                _ => {}
            }
        }
        if let (Some(k), Some(c)) = (key, content) {
            tags.entry(k).or_insert(c); // first one wins
        }
    }
    let pick = |names: &[&str]| names.iter().find_map(|n| tags.get(*n).cloned());

    let page_title = re(&TITLE, r"(?is)<title[^>]*>(.*?)</title>")
        .captures(html)
        .map(|c| c[1].to_string());

    Meta {
        title: pick(&["og:title", "twitter:title"]).or(page_title).and_then(|t| clean(&t, 200)),
        description: pick(&["og:description", "twitter:description", "description"]).and_then(|t| clean(&t, 400)),
        site_name: pick(&["og:site_name"])
            .and_then(|t| clean(&t, 100))
            .or_else(|| base.host_str().map(|h| h.trim_start_matches("www.").to_string())),
        image: pick(&["og:image", "og:image:url", "twitter:image"])
            .and_then(|i| base.join(html_escape::decode_html_entities(i.trim()).as_ref()).ok()),
    }
}

// ---------------------------------------------------------------------------------------------
// Fetching
// ---------------------------------------------------------------------------------------------

async fn read_body(mut resp: reqwest::Response, max: usize, truncate: bool) -> Option<Vec<u8>> {
    if !truncate && resp.content_length().map_or(false, |n| n > max as u64) {
        return None;
    }
    let mut out = Vec::new();
    while let Some(chunk) = resp.chunk().await.ok()? {
        if out.len() + chunk.len() > max {
            if truncate {
                out.extend_from_slice(&chunk[..max - out.len()]);
                break;
            }
            return None;
        }
        out.extend_from_slice(&chunk);
    }
    Some(out)
}

fn content_type(resp: &reqwest::Response) -> String {
    resp.headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub struct Fetcher {
    client: Client,
    allow_private: bool,
}

/// The one the app uses. (`allow_private = true` exists only so tests can talk to localhost.)
pub fn fetcher() -> &'static Fetcher {
    static F: OnceLock<Fetcher> = OnceLock::new();
    F.get_or_init(|| Fetcher::new(false))
}

impl Fetcher {
    pub fn new(allow_private: bool) -> Self {
        let client = Client::builder()
            .dns_resolver(Arc::new(SafeResolver { allow_private }))
            .redirect(redirect::Policy::custom(move |attempt| {
                if attempt.previous().len() >= 3 {
                    attempt.error("too many redirects")
                } else if !allow_private && !url_allowed(attempt.url()) {
                    attempt.error("redirect target not allowed")
                } else {
                    attempt.follow()
                }
            }))
            .timeout(Duration::from_secs(6))
            .connect_timeout(Duration::from_secs(3))
            .user_agent("Mozilla/5.0 (compatible; FishcordBot/1.0; link preview)")
            .build()
            .expect("failed to build link preview http client");
        Self { client, allow_private }
    }

    fn ok_url(&self, u: &Url) -> bool {
        self.allow_private || url_allowed(u)
    }

    async fn fetch_page(&self, url: &Url) -> Option<(Url, String)> {
        let resp = self
            .client
            .get(url.clone())
            .header(header::ACCEPT, "text/html,application/xhtml+xml")
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let ct = content_type(&resp);
        if !(ct.contains("text/html") || ct.contains("application/xhtml")) {
            return None;
        }
        let final_url = resp.url().clone();
        let bytes = read_body(resp, MAX_PAGE_BYTES, true).await?;
        Some((final_url, String::from_utf8_lossy(&bytes).into_owned()))
    }

    /// Download, validate, shrink and store the preview image. Returns (key, width, height).
    async fn fetch_image(&self, url: &Url) -> Option<(String, u32, u32)> {
        let resp = self
            .client
            .get(url.clone())
            .header(header::ACCEPT, "image/*")
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let bytes = read_body(resp, MAX_IMAGE_BYTES, false).await?;
        let sniffed = media::sniff_image(&bytes)?; // trust the bytes, not the Content-Type
        let (w, h) = media::image_dimensions(&bytes)?;
        if w > MAX_IMAGE_INPUT_SIDE || h > MAX_IMAGE_INPUT_SIDE {
            return None;
        }
        let (out, kind) =
            tokio::task::spawn_blocking(move || media::reencode_image(&bytes, &sniffed, PREVIEW_IMAGE_SIDE))
                .await
                .ok()?
                .ok()?;
        let (ow, oh) = media::image_dimensions(&out)?;
        let key = format!("embeds/{}.{}", Uuid::now_v7(), kind.ext);
        media::store(&key, &out).await.ok()?;
        Some((key, ow, oh))
    }

    pub async fn embed(&self, url: &Url) -> Option<Embed> {
        if !self.ok_url(url) {
            return None;
        }
        let (final_url, html) = self.fetch_page(url).await?;
        let meta = parse_meta(&html, &final_url);
        if meta.title.is_none() && meta.description.is_none() && meta.image.is_none() {
            return None;
        }
        let image = match &meta.image {
            Some(img) if self.ok_url(img) => self.fetch_image(img).await,
            _ => None,
        };
        Some(Embed {
            url: url.to_string(),
            title: meta.title,
            description: meta.description,
            site_name: meta.site_name,
            image_key: image.as_ref().map(|i| i.0.clone()),
            image_width: image.as_ref().map(|i| i.1),
            image_height: image.as_ref().map(|i| i.2),
        })
    }
}

/// Everything previewable in `content`, fetched one after another.
pub async fn embeds_for(content: &str) -> Vec<Embed> {
    let mut out = Vec::new();
    for url in extract_urls(content) {
        if let Some(e) = fetcher().embed(&url).await {
            out.push(e);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn blocks_private_and_reserved_addresses() {
        for ip in [
            "127.0.0.1", "10.1.2.3", "172.16.0.5", "172.31.255.255", "192.168.1.1", "169.254.169.254",
            "0.0.0.0", "100.64.0.1", "224.0.0.1", "255.255.255.255", "192.0.2.1", "198.18.0.1",
            "::1", "::", "fe80::1", "fc00::1", "fd12:3456::1", "ff02::1", "::ffff:127.0.0.1",
            "::ffff:10.0.0.1", "64:ff9b::7f00:1", "2002:7f00:1::1", "::127.0.0.1", "2001:db8::1",
        ] {
            assert!(!is_public_ip(ip.parse().unwrap()), "{ip} should be blocked");
        }
        for ip in ["8.8.8.8", "1.1.1.1", "93.184.216.34", "172.32.0.1", "2606:4700:4700::1111", "::ffff:8.8.8.8"] {
            assert!(is_public_ip(ip.parse().unwrap()), "{ip} should be allowed");
        }
    }

    #[test]
    fn url_rules() {
        assert!(url_allowed(&u("https://example.com/a?b=1")));
        assert!(url_allowed(&u("http://example.com:8080/")));
        for bad in [
            "ftp://example.com/", "file:///etc/passwd", "http://127.0.0.1/", "http://localhost/",
            "http://foo.localhost/", "http://printer.local/", "http://db.internal/", "http://example.com:22/",
            "http://example.com:6379/", "http://user:pw@example.com/", "http://[::1]/",
            "http://2130706433/",   // decimal form of 127.0.0.1
            "http://0x7f.1/",       // hex form
            "http://169.254.169.254/latest/meta-data/",
        ] {
            assert!(!url_allowed(&u(bad)), "{bad} should be blocked");
        }
    }

    #[test]
    fn resolver_filter_drops_private_results() {
        let addrs: Vec<SocketAddr> = vec!["127.0.0.1:0".parse().unwrap(), "8.8.8.8:0".parse().unwrap(), "[::1]:0".parse().unwrap()];
        let kept = keep_public(addrs.clone(), false);
        assert_eq!(kept, vec!["8.8.8.8:0".parse::<SocketAddr>().unwrap()]);
        assert_eq!(keep_public(addrs, true).len(), 3);
    }

    #[test]
    fn finds_urls_with_the_right_exclusions() {
        let urls = extract_urls(
            "look https://a.example/x, and (https://b.example/y). again https://a.example/x \
             <https://hidden.example/> `https://code.example/` http://127.0.0.1/admin \
             ```\nhttps://block.example/\n``` https://c.example/z https://d.example/extra",
        );
        let s: Vec<String> = urls.iter().map(|u| u.to_string()).collect();
        assert_eq!(s, vec!["https://a.example/x", "https://b.example/y", "https://c.example/z"]);
    }

    #[test]
    fn parses_open_graph_and_falls_back() {
        let base = u("https://www.example.com/post/1");
        let html = r#"<html><head><title>Fallback &amp; title</title>
            <meta property="og:title" content="The &quot;Real&quot; Title">
            <meta property='og:description' content='  line one
               line two  '>
            <meta name="og:image" content="/img/cover.png">
            <META PROPERTY="og:site_name" CONTENT="Example">
            </head></html>"#;
        let m = parse_meta(html, &base);
        assert_eq!(m.title.as_deref(), Some("The \"Real\" Title"));
        assert_eq!(m.description.as_deref(), Some("line one line two"));
        assert_eq!(m.site_name.as_deref(), Some("Example"));
        assert_eq!(m.image.as_ref().map(|i| i.as_str()), Some("https://www.example.com/img/cover.png"));

        let plain = parse_meta("<title> Just  a title </title>", &base);
        assert_eq!(plain.title.as_deref(), Some("Just a title"));
        assert_eq!(plain.site_name.as_deref(), Some("example.com"));
        assert_eq!(parse_meta("<p>nothing</p>", &base).title, None);
    }

    /// Needs a local web server; run by hand with PREVIEW_TEST_URL=http://127.0.0.1:PORT/page.html
    #[tokio::test]
    async fn live_fetch_against_local_server() {
        let Ok(raw) = std::env::var("PREVIEW_TEST_URL") else { return };
        let url = u(&raw);
        // the real fetcher must refuse a loopback target...
        assert!(Fetcher::new(false).embed(&url).await.is_none(), "SSRF guard failed to block loopback");
        // ...and the test-only permissive one proves the fetch/parse/image pipeline works
        let e = Fetcher::new(true).embed(&url).await.expect("embed");
        println!("{e:#?}");
        assert_eq!(e.title.as_deref(), Some("Hello & welcome"));
        let key = e.image_key.expect("image key");
        let (w, h) = (e.image_width.unwrap(), e.image_height.unwrap());
        assert!(w <= PREVIEW_IMAGE_SIDE && h <= PREVIEW_IMAGE_SIDE && w > 0, "image should be shrunk: {w}x{h}");
        assert!(media::media_dir().join(&key).exists(), "image file should be stored");
        // a page that redirects, an oversized body, and a non-html page
        assert!(Fetcher::new(true).embed(&u(&raw.replace("page.html", "redir"))).await.is_some(), "redirect followed");
        assert!(Fetcher::new(true).embed(&u(&raw.replace("page.html", "data.bin"))).await.is_none(), "non-html skipped");
    }
}
