use axum::{
    body::Body,
    extract::State,
    http::{header, HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode},
    middleware::Next,
    response::{IntoResponse, Redirect, Response},
    Json,
};
use flate2::read::GzDecoder;
use std::{
    collections::HashMap,
    io::Read,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
use tower_http::cors::{AllowOrigin, CorsLayer};

use crate::packs_auth;

/// Default body limit for standard JSON API routes (auth, comments, packs, search, etc.): 2 MiB.
pub const DEFAULT_JSON_BODY_LIMIT: usize = 2 * 1024 * 1024;
/// Compressed body limit for Auction House & Codex batch uploads: 16 MiB (32 MiB decompressed cap).
pub const BATCH_INGEST_BODY_LIMIT: usize = 16 * 1024 * 1024;
pub const MAX_DECOMPRESSED_INGEST_BYTES: usize = 32 * 1024 * 1024;
/// Raw combat log upload limit (`WoWCombatLog.txt` / `.gz`): 128 MiB compressed, 512 MiB decompressed stream cap.
pub const RAW_LOG_UPLOAD_BODY_LIMIT: usize = 128 * 1024 * 1024;
pub const MAX_DECOMPRESSED_RAW_LOG_BYTES: u64 = 512 * 1024 * 1024;
/// Private Cloud WTF `.zip` archive upload limit per snapshot: 64 MiB.
pub const CLOUD_WTF_BACKUP_BODY_LIMIT: usize = 64 * 1024 * 1024;

pub const HSTS_HEADER_VALUE: &str = "max-age=63072000; includeSubDomains; preload";
pub const API_CSP: &str = "default-src 'none'; frame-ancestors 'none'";
pub const PERMISSIONS_POLICY_VALUE: &str =
    "accelerometer=(), camera=(), geolocation=(), gyroscope=(), magnetometer=(), microphone=(), payment=(), usb=()";

const SPA_CSP_HTTPS: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: https:; font-src 'self' data:; connect-src 'self' https://lite-forge.app https://liteforge.fly.dev https://liteforge-market.fly.dev https://liteforge.gg https://www.liteforge.gg; frame-src https://www.youtube-nocookie.com https://www.youtube.com; object-src 'none'; base-uri 'self'; frame-ancestors 'none'; form-action 'self' https://oauth.battle.net https://*.battle.net https://battle.net https://*.blizzard.com; upgrade-insecure-requests";

const SPA_CSP_DEV_HTTP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: https: http:; font-src 'self' data:; connect-src 'self' https://lite-forge.app https://liteforge.fly.dev https://liteforge-market.fly.dev https://liteforge.gg https://www.liteforge.gg http://localhost:* http://127.0.0.1:*; frame-src https://www.youtube-nocookie.com https://www.youtube.com; object-src 'none'; base-uri 'self'; frame-ancestors 'none'; form-action 'self' https://oauth.battle.net https://*.battle.net https://battle.net https://*.blizzard.com http://127.0.0.1:* http://localhost:*";

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Validates and normalizes the `Host` header against Host-header / CRLF / open-redirect injection.
pub fn sanitize_host(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::HOST)?.to_str().ok()?.trim();
    if raw.is_empty() || raw.len() > 253 {
        return None;
    }
    if !raw
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':' | b'[' | b']'))
    {
        return None;
    }
    if raw.starts_with('.') || raw.starts_with(':') || raw.contains("..") {
        return None;
    }
    Some(raw.to_ascii_lowercase())
}

/// True only for local loopback hosts (`localhost`, `127.0.0.1`, `[::1]`) with optional `:port`.
pub fn is_loopback_host(host: &str) -> bool {
    let h = host.trim().to_ascii_lowercase();
    if h == "::1" || h == "[::1]" || h.starts_with("[::1]:") {
        return true;
    }
    let name = h.split(':').next().unwrap_or("");
    name == "localhost" || name == "127.0.0.1"
}

pub fn forwarded_proto(headers: &HeaderMap) -> Option<&'static str> {
    let raw = headers.get("x-forwarded-proto")?.to_str().ok()?;
    let first = raw.split(',').next()?.trim();
    if first.eq_ignore_ascii_case("https") {
        Some("https")
    } else if first.eq_ignore_ascii_case("http") {
        Some("http")
    } else {
        None
    }
}

pub fn enforce_https_env_enabled() -> bool {
    std::env::var("LITEFORGE_ENFORCE_HTTPS")
        .ok()
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false)
}

/// Determines whether this request/deployment is operating in HTTPS production mode.
/// Any non-loopback host always resolves to HTTPS so session cookies and OAuth callbacks never downgrade to HTTP.
pub fn is_https_or_production(headers: &HeaderMap) -> bool {
    if forwarded_proto(headers) == Some("https") || enforce_https_env_enabled() {
        return true;
    }
    if let Ok(pub_url) = std::env::var("LITEFORGE_PUBLIC_URL") {
        if pub_url.trim().starts_with("https://") {
            return true;
        }
    }
    match sanitize_host(headers) {
        Some(host) => !is_loopback_host(&host),
        None => false,
    }
}

/// Resolves the canonical public base URL for OAuth callbacks & links.
/// Never permits `http://` on non-loopback hosts in production.
pub fn resolve_secure_public_base_url(headers: &HeaderMap) -> String {
    if let Ok(explicit) = std::env::var("LITEFORGE_PUBLIC_URL") {
        let trimmed = explicit.trim().trim_end_matches('/');
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if let Some(host) = sanitize_host(headers) {
        if is_loopback_host(&host) && forwarded_proto(headers) != Some("https") {
            return format!("http://{}", host);
        }
        return format!("https://{}", host);
    }
    "https://lite-forge.app".to_string()
}

/// Computes an `https://...` redirect target when an insecure HTTP request arrives in production.
/// Internal `/health` probes and loopback (`localhost` / `127.0.0.1`) dev requests are exempted.
pub fn https_redirect_target(
    path: &str,
    path_and_query: Option<&str>,
    headers: &HeaderMap,
    enforce_https_flag: bool,
) -> Option<String> {
    if path == "/health" {
        return None;
    }
    let host = match sanitize_host(headers) {
        Some(h) if is_loopback_host(&h) => return None,
        Some(h) => h,
        None if enforce_https_flag => "lite-forge.app".to_string(),
        None => return None,
    };

    let proto = forwarded_proto(headers);
    let needs_redirect = proto == Some("http") || (enforce_https_flag && proto != Some("https"));
    if !needs_redirect {
        return None;
    }

    let pq = path_and_query.unwrap_or(path);
    let safe_pq = if pq.starts_with('/')
        && !pq.starts_with("//")
        && !pq.contains('\\')
        && !pq.chars().any(|c| c.is_control())
    {
        pq
    } else {
        "/"
    };
    Some(format!("https://{}{}", host, safe_pq))
}

pub fn build_spa_csp(is_https: bool) -> &'static str {
    if is_https {
        SPA_CSP_HTTPS
    } else {
        SPA_CSP_DEV_HTTP
    }
}

pub fn build_spa_csp_with_nonce(is_https: bool, nonce: &str) -> String {
    if is_https {
        format!(
            "default-src 'self'; script-src 'self' 'nonce-{nonce}'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: https:; font-src 'self' data:; connect-src 'self' https://lite-forge.app https://liteforge.fly.dev https://liteforge-market.fly.dev https://liteforge.gg https://www.liteforge.gg; object-src 'none'; base-uri 'self'; frame-ancestors 'none'; form-action 'self' https://oauth.battle.net https://*.battle.net https://battle.net https://*.blizzard.com; upgrade-insecure-requests"
        )
    } else {
        format!(
            "default-src 'self'; script-src 'self' 'nonce-{nonce}'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: https: http:; font-src 'self' data:; connect-src 'self' https://lite-forge.app https://liteforge.fly.dev https://liteforge-market.fly.dev https://liteforge.gg https://www.liteforge.gg http://localhost:* http://127.0.0.1:*; object-src 'none'; base-uri 'self'; frame-ancestors 'none'; form-action 'self' https://oauth.battle.net https://*.battle.net https://battle.net https://*.blizzard.com http://127.0.0.1:* http://localhost:*"
        )
    }
}

pub fn build_nonce_html_csp(nonce: &str, allow_self_fetch: bool) -> String {
    let connect = if allow_self_fetch { "'self'" } else { "'none'" };
    format!(
        "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'unsafe-inline'; img-src 'self' data:; connect-src {connect}; object-src 'none'; base-uri 'none'; frame-ancestors 'none'"
    )
}

/// Strict CORS origin allowlist for Web App, Tauri Desktop WebView, and localhost dev servers.
pub fn is_allowed_origin(origin: &str) -> bool {
    let o = origin.trim().trim_end_matches('/');
    if o.is_empty() || o == "null" {
        return false;
    }
    if matches!(
        o,
        "https://lite-forge.app"
            | "https://www.lite-forge.app"
            | "https://liteforge.gg"
            | "https://www.liteforge.gg"
            | "https://liteforge.fly.dev"
            | "https://liteforge-market.fly.dev"
            | "tauri://localhost"
            | "http://tauri.localhost"
            | "https://tauri.localhost"
            | "http://localhost"
            | "http://127.0.0.1"
    ) {
        return true;
    }
    if let Ok(custom) = std::env::var("LITEFORGE_PUBLIC_URL") {
        let custom_clean = custom.trim().trim_end_matches('/');
        if !custom_clean.is_empty() && o.eq_ignore_ascii_case(custom_clean) {
            return true;
        }
    }
    for prefix in ["http://localhost:", "http://127.0.0.1:"] {
        if let Some(port_str) = o.strip_prefix(prefix) {
            if port_str.parse::<u16>().map(|p| p > 0).unwrap_or(false) {
                return true;
            }
        }
    }
    false
}

pub fn build_cors_layer() -> CorsLayer {
    CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(|origin: &HeaderValue, _req| {
            origin.to_str().map(is_allowed_origin).unwrap_or(false)
        }))
        .allow_methods([Method::GET, Method::POST, Method::DELETE, Method::OPTIONS])
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::CONTENT_ENCODING,
            header::ACCEPT,
        ])
        .allow_credentials(true)
}

fn extract_origin_from_referer(referer: &str) -> Option<String> {
    let trimmed = referer.trim();
    let rest = if let Some(r) = trimmed.strip_prefix("https://") {
        ("https://", r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        ("http://", r)
    } else {
        return None;
    };
    let authority = rest.1.split('/').next()?.trim();
    if authority.is_empty() {
        return None;
    }
    Some(format!("{}{}", rest.0, authority.to_ascii_lowercase()))
}

fn origin_matches_request(origin: &str, headers: &HeaderMap) -> bool {
    let clean = origin.trim().trim_end_matches('/').to_ascii_lowercase();
    if is_allowed_origin(&clean) {
        return true;
    }
    if let Some(host) = sanitize_host(headers) {
        if clean == format!("https://{}", host) {
            return true;
        }
        if is_loopback_host(&host) && clean == format!("http://{}", host) {
            return true;
        }
    }
    false
}

/// CSRF protection for cookie-authenticated state-changing requests (`POST`, `PUT`, `DELETE`, `PATCH`).
/// Requests authenticated via explicit `Authorization: Bearer ...` or unauthenticated endpoints
/// are unaffected; requests relying on ambient `Cookie: lf_session=...` must come from a same-origin context.
pub fn verify_csrf_for_cookie_mutation(
    method: &Method,
    headers: &HeaderMap,
) -> Result<(), &'static str> {
    if !matches!(
        *method,
        Method::POST | Method::PUT | Method::DELETE | Method::PATCH
    ) {
        return Ok(());
    }
    if packs_auth::extract_bearer_token(headers).is_some() {
        return Ok(());
    }
    if packs_auth::extract_cookie_token(headers).is_none() {
        return Ok(());
    }

    let mut verified_same_origin = false;
    if let Some(sfs) = headers.get("sec-fetch-site").and_then(|v| v.to_str().ok()) {
        let sfs_clean = sfs.trim();
        if sfs_clean.eq_ignore_ascii_case("cross-site") {
            return Err("Cross-site cookie request blocked by CSRF policy");
        }
        if sfs_clean.eq_ignore_ascii_case("same-origin") {
            verified_same_origin = true;
        }
    }

    if let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        let trimmed = origin.trim();
        if trimmed == "null" || !origin_matches_request(trimmed, headers) {
            return Err("Cross-origin cookie request blocked by CSRF policy");
        }
        return Ok(());
    }

    if let Some(referer) = headers.get(header::REFERER).and_then(|v| v.to_str().ok()) {
        if let Some(ref_origin) = extract_origin_from_referer(referer) {
            if !origin_matches_request(&ref_origin, headers) {
                return Err("Cross-origin Referer cookie request blocked by CSRF policy");
            }
            return Ok(());
        }
    }

    if verified_same_origin {
        return Ok(());
    }

    Err("Missing same-origin Origin/Referer header on cookie-authenticated mutation")
}

// ============================================================================
// URL, Redirect, Script-JSON & Allowlist HTML Sanitization
// ============================================================================

/// Strictly validates a relative in-app `return_to` path against open redirects
/// (`//evil.com`, `/\evil.com`), header injection, and HTML/script breakout.
pub fn validate_relative_return_to(raw: Option<&str>, fallback: &str) -> String {
    let Some(s) = raw.map(str::trim).filter(|v| !v.is_empty()) else {
        return fallback.to_string();
    };
    if s.len() > 200
        || !s.starts_with('/')
        || s.starts_with("//")
        || s.contains('\\')
        || s.chars()
            .any(|c| c.is_control() || matches!(c, '<' | '>' | '"' | '\''))
    {
        return fallback.to_string();
    }
    s.to_string()
}

/// Escapes serialized JSON so embedding it inside an HTML `<script>` tag cannot
/// break out via `</script>`, `<!--`, or JS line separators (`U+2028`/`U+2029`).
pub fn escape_json_for_script_tag(json: &str) -> String {
    json.replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// Validates an external `http://` or `https://` URL (rejecting `javascript:`, `data:`,
/// `vbscript:`, control chars, and protocol-relative URLs).
pub fn sanitize_external_http_url(raw: &str) -> Option<String> {
    let decoded = decode_basic_html_entities(raw);
    let cleaned: String = decoded
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{200B}'..='\u{200F}' | '\u{FEFF}'))
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if (lower.starts_with("https://") || lower.starts_with("http://"))
        && !trimmed.contains(char::is_whitespace)
    {
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn decode_basic_html_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some(semi_rel) = input[i..].find(';') {
                if semi_rel <= 10 {
                    let ent = &input[i + 1..i + semi_rel];
                    let decoded_ch = if let Some(hex) =
                        ent.strip_prefix("#x").or_else(|| ent.strip_prefix("#X"))
                    {
                        u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
                    } else if let Some(dec) = ent.strip_prefix('#') {
                        dec.parse::<u32>().ok().and_then(char::from_u32)
                    } else {
                        match ent.to_ascii_lowercase().as_str() {
                            "amp" => Some('&'),
                            "lt" => Some('<'),
                            "gt" => Some('>'),
                            "quot" => Some('"'),
                            "apos" => Some('\''),
                            "colon" => Some(':'),
                            "tab" => Some('\t'),
                            "newline" => Some('\n'),
                            _ => None,
                        }
                    };
                    if let Some(ch) = decoded_ch {
                        out.push(ch);
                        i += semi_rel + 1;
                        continue;
                    }
                }
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn escape_html_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\'', "&#39;")
}

/// Strict allowlist HTML sanitizer for untrusted third-party HTML (CurseForge addon
/// descriptions, Blizzard forum blue posts).
///
/// - Drops dangerous subtrees entirely (`script`, `style`, `svg`, `math`, `iframe`,
///   `object`, `embed`, `form`, `meta`, `base`, `link`, `input`, `button`, `template`, etc.).
/// - Permits only safe semantic HTML tags.
/// - Strips ALL attributes except validated `href` (`https://`/`http://`) on `<a>`,
///   validated `src` + escaped `alt` on `<img>`, and numeric `colspan`/`rowspan` on `<th>`/`<td>`.
/// - Forces `rel="noopener noreferrer" target="_blank"` on links and `loading="lazy"` on images.
pub fn sanitize_untrusted_html(raw: &str) -> String {
    const DROP_SUBTREE: &[&str] = &[
        "script", "style", "iframe", "object", "embed", "form", "svg", "math", "template",
        "noscript", "head", "title", "meta", "base", "link", "textarea", "select", "option",
        "input", "button", "audio", "video", "source", "canvas", "applet", "frameset", "frame",
    ];
    const ALLOWED_TAGS: &[&str] = &[
        "p", "br", "hr", "div", "span", "h1", "h2", "h3", "h4", "h5", "h6", "strong", "b", "em",
        "i", "u", "s", "del", "ins", "code", "pre", "blockquote", "ul", "ol", "li", "table",
        "thead", "tbody", "tfoot", "tr", "th", "td", "a", "img", "details", "summary", "figure",
        "figcaption", "dl", "dt", "dd", "sup", "sub", "small", "mark",
    ];
    const VOID_TAGS: &[&str] = &["br", "hr", "img"];

    let mut out = String::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    let mut drop_stack: Vec<String> = Vec::new();

    while i < bytes.len() {
        if bytes[i] != b'<' {
            let next_lt = raw[i..].find('<').map(|rel| i + rel).unwrap_or(bytes.len());
            if drop_stack.is_empty() {
                out.push_str(&raw[i..next_lt]);
            }
            i = next_lt;
            continue;
        }

        // HTML comments `<!-- ... -->` -> strip completely
        if raw[i..].starts_with("<!--") {
            if let Some(end_rel) = raw[i + 4..].find("-->") {
                i = i + 4 + end_rel + 3;
            } else {
                break;
            }
            continue;
        }

        // Find end of tag (respecting single/double quotes so `>` inside attributes doesn't split)
        let mut j = i + 1;
        let mut quote: Option<u8> = None;
        while j < bytes.len() {
            let b = bytes[j];
            if let Some(q) = quote {
                if b == q {
                    quote = None;
                }
            } else if b == b'"' || b == b'\'' {
                quote = Some(b);
            } else if b == b'>' {
                break;
            }
            j += 1;
        }
        if j >= bytes.len() {
            // Unclosed tag at EOF — drop safely instead of emitting raw `<...`
            break;
        }

        let inner = raw[i + 1..j].trim();
        i = j + 1;

        if inner.is_empty() || inner.starts_with('!') || inner.starts_with('?') {
            continue;
        }

        let is_closing = inner.starts_with('/');
        let rest = if is_closing { inner[1..].trim_start() } else { inner };
        let name_end = rest
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != ':')
            .unwrap_or(rest.len());
        let tag = rest[..name_end].to_ascii_lowercase();
        if tag.is_empty() {
            continue;
        }
        let attr_str = rest[name_end..].trim();
        let is_self_closing = attr_str.ends_with('/');

        if is_closing {
            if let Some(top) = drop_stack.last() {
                if top == &tag {
                    drop_stack.pop();
                }
                continue;
            }
            if ALLOWED_TAGS.contains(&tag.as_str()) && !VOID_TAGS.contains(&tag.as_str()) {
                out.push_str("</");
                out.push_str(&tag);
                out.push('>');
            }
            continue;
        }

        if !drop_stack.is_empty() {
            if DROP_SUBTREE.contains(&tag.as_str()) && !is_self_closing {
                drop_stack.push(tag);
            }
            continue;
        }

        if DROP_SUBTREE.contains(&tag.as_str()) {
            if !is_self_closing
                && !matches!(
                    tag.as_str(),
                    "meta" | "base" | "link" | "input" | "embed" | "source" | "frame"
                )
            {
                drop_stack.push(tag);
            }
            continue;
        }

        if !ALLOWED_TAGS.contains(&tag.as_str()) {
            // Unwrap unknown benign tags while keeping their inner text/children
            continue;
        }

        let attrs = parse_html_tag_attrs(attr_str.trim_end_matches('/'));

        match tag.as_str() {
            "a" => {
                if let Some(raw_href) = attrs.get("href") {
                    if let Some(safe_href) = sanitize_external_http_url(raw_href) {
                        out.push_str("<a href=\"");
                        out.push_str(&escape_html_attr(&safe_href));
                        out.push_str("\" target=\"_blank\" rel=\"noopener noreferrer\">");
                    } else {
                        out.push_str("<a>");
                    }
                } else {
                    out.push_str("<a>");
                }
            }
            "img" => {
                if let Some(raw_src) = attrs.get("src") {
                    if let Some(safe_src) = sanitize_external_http_url(raw_src) {
                        out.push_str("<img src=\"");
                        out.push_str(&escape_html_attr(&safe_src));
                        out.push_str("\" loading=\"lazy\"");
                        if let Some(alt) = attrs.get("alt") {
                            let clean_alt = decode_basic_html_entities(alt);
                            let capped: String = clean_alt.chars().take(200).collect();
                            out.push_str(" alt=\"");
                            out.push_str(&escape_html_attr(&capped));
                            out.push('"');
                        }
                        out.push_str(" />");
                    }
                }
            }
            "th" | "td" => {
                out.push('<');
                out.push_str(&tag);
                for key in ["colspan", "rowspan"] {
                    if let Some(v) = attrs.get(key) {
                        if let Ok(n) = v.trim().parse::<u16>() {
                            if (1..=32).contains(&n) {
                                out.push(' ');
                                out.push_str(key);
                                out.push_str("=\"");
                                out.push_str(&n.to_string());
                                out.push('"');
                            }
                        }
                    }
                }
                out.push('>');
            }
            "br" | "hr" => {
                out.push('<');
                out.push_str(&tag);
                out.push_str(" />");
            }
            _ => {
                out.push('<');
                out.push_str(&tag);
                out.push('>');
            }
        }
    }

    out
}

fn parse_html_tag_attrs(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'>'
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let name = raw[name_start..i].to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut val = String::new();
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let v_start = i;
                while i < bytes.len() && bytes[i] != q {
                    i += 1;
                }
                val = raw[v_start..i].to_string();
                if i < bytes.len() {
                    i += 1;
                }
            } else {
                let v_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                    i += 1;
                }
                val = raw[v_start..i].to_string();
            }
        }
        if !name.is_empty() {
            map.entry(name).or_insert(val);
        }
    }
    map
}

// ============================================================================
// Bounded Gzip Decompression (Zip-Bomb Protection)
// ============================================================================

pub fn maybe_decompress_gzip_bounded(
    headers: &HeaderMap,
    body: &[u8],
    max_decompressed_bytes: usize,
) -> Result<Vec<u8>, String> {
    let is_gzip = headers
        .get(header::CONTENT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_ascii_lowercase().contains("gzip"))
        .unwrap_or(false)
        || (body.len() >= 2 && body[0] == 0x1f && body[1] == 0x8b);

    if is_gzip {
        let dec = GzDecoder::new(body);
        let mut limited = dec.take((max_decompressed_bytes as u64).saturating_add(1));
        let mut out = Vec::with_capacity(body.len().min(1024 * 1024));
        limited
            .read_to_end(&mut out)
            .map_err(|e| format!("Invalid gzip payload: {}", e))?;
        if out.len() > max_decompressed_bytes {
            return Err(format!(
                "Decompressed payload exceeds {} MiB limit",
                max_decompressed_bytes / (1024 * 1024)
            ));
        }
        Ok(out)
    } else {
        if body.len() > max_decompressed_bytes {
            return Err(format!(
                "Payload exceeds {} MiB limit",
                max_decompressed_bytes / (1024 * 1024)
            ));
        }
        Ok(body.to_vec())
    }
}

// ============================================================================
// Per-IP Sliding-Window Rate Limiter
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RateBucket {
    AuthFlow,
    AuthCheck,
    WriteApi,
    ReadApi,
}

impl RateBucket {
    pub fn limit_per_minute(self) -> u32 {
        match self {
            RateBucket::AuthFlow => 40,
            RateBucket::AuthCheck => 120,
            RateBucket::WriteApi => 90,
            RateBucket::ReadApi => 600,
        }
    }
}

pub fn classify_rate_bucket(method: &Method, path: &str) -> Option<RateBucket> {
    if path == "/health" || path.starts_with("/assets/") {
        return None;
    }
    if path == "/auth/login" || path == "/login" {
        return Some(RateBucket::AuthCheck);
    }
    if path.starts_with("/api/v1/auth/") {
        if *method == Method::POST
            || path == "/api/v1/auth/bnet/authorize"
            || path == "/api/v1/auth/bnet/callback"
        {
            return Some(RateBucket::AuthFlow);
        }
        return Some(RateBucket::AuthCheck);
    }
    if path.starts_with("/_serverFn") {
        return Some(RateBucket::ReadApi);
    }
    if path.starts_with("/api/") {
        if matches!(
            *method,
            Method::POST | Method::PUT | Method::DELETE | Method::PATCH
        ) {
            return Some(RateBucket::WriteApi);
        }
        return Some(RateBucket::ReadApi);
    }
    None
}

/// Extracts authoritative client IP on Fly.io (`Fly-Client-IP` cannot be spoofed through Fly's edge),
/// falling back to `X-Forwarded-For` or `"local"` in dev/tests.
pub fn extract_client_ip(headers: &HeaderMap) -> String {
    if let Some(fly_ip) = headers
        .get("fly-client-ip")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return fly_ip.chars().take(64).collect();
    }
    if let Some(xff) = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return xff.chars().take(64).collect();
    }
    "local".to_string()
}

struct WindowEntry {
    window_start: u64,
    count: u32,
}

struct RateLimiterInner {
    entries: HashMap<(String, RateBucket), WindowEntry>,
    last_cleanup: u64,
}

#[derive(Clone)]
pub struct RateLimiter {
    inner: Arc<Mutex<RateLimiterInner>>,
    window_secs: u64,
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self::new(60)
    }
}

impl RateLimiter {
    pub fn new(window_secs: u64) -> Self {
        Self {
            inner: Arc::new(Mutex::new(RateLimiterInner {
                entries: HashMap::new(),
                last_cleanup: 0,
            })),
            window_secs: window_secs.max(1),
        }
    }

    /// Checks and increments `(client_ip, bucket)`. Returns `Err(retry_after_secs)` if rate-limited.
    pub fn check(&self, client_ip: &str, bucket: RateBucket, now: u64) -> Result<(), u64> {
        let limit = bucket.limit_per_minute();
        let mut guard = self.inner.lock().unwrap();

        if guard.entries.len() > 2048 || now.saturating_sub(guard.last_cleanup) >= self.window_secs
        {
            let win = self.window_secs;
            guard
                .entries
                .retain(|_, entry| now.saturating_sub(entry.window_start) < win);
            guard.last_cleanup = now;
        }

        let entry = guard
            .entries
            .entry((client_ip.to_string(), bucket))
            .or_insert(WindowEntry {
                window_start: now,
                count: 0,
            });

        if now.saturating_sub(entry.window_start) >= self.window_secs {
            entry.window_start = now;
            entry.count = 0;
        }

        if entry.count >= limit {
            let elapsed = now.saturating_sub(entry.window_start);
            let retry_after = self.window_secs.saturating_sub(elapsed).max(1);
            return Err(retry_after);
        }

        entry.count += 1;
        Ok(())
    }
}

// ============================================================================
// Unified Production Security Middleware
// ============================================================================

#[derive(Clone)]
pub struct SecurityState {
    pub limiter: RateLimiter,
    pub enforce_https: bool,
}

impl Default for SecurityState {
    fn default() -> Self {
        Self {
            limiter: RateLimiter::default(),
            enforce_https: enforce_https_env_enabled(),
        }
    }
}

fn attach_common_security_headers(
    headers: &mut HeaderMap,
    path: &str,
    is_https: bool,
) {
    if is_https {
        headers.insert(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static(HSTS_HEADER_VALUE),
        );
    }
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    headers.insert(
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static(PERMISSIONS_POLICY_VALUE),
    );
    headers.insert(
        HeaderName::from_static("cross-origin-opener-policy"),
        HeaderValue::from_static("same-origin"),
    );
    headers.insert(
        HeaderName::from_static("x-permitted-cross-domain-policies"),
        HeaderValue::from_static("none"),
    );

    let is_auth_route =
        path.starts_with("/api/v1/auth/") || path.starts_with("/auth/") || path == "/login";
    if is_auth_route {
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store, no-cache, must-revalidate"),
        );
    }

    if !headers.contains_key(header::CONTENT_SECURITY_POLICY) {
        let csp = if path.starts_with("/api/") {
            API_CSP
        } else {
            build_spa_csp(is_https)
        };
        if let Ok(val) = HeaderValue::from_str(csp) {
            headers.insert(header::CONTENT_SECURITY_POLICY, val);
        }
    }
}

pub async fn security_middleware(
    State(sec): State<SecurityState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    let path = req.uri().path().to_string();
    let pq = req.uri().path_and_query().map(|v| v.as_str().to_string());
    let method = req.method().clone();
    let req_headers = req.headers().clone();
    let is_https = is_https_or_production(&req_headers);

    // 1. Production HTTPS-only enforcement (`308 Permanent Redirect` preserves method & body)
    if let Some(https_target) =
        https_redirect_target(&path, pq.as_deref(), &req_headers, sec.enforce_https)
    {
        let mut resp = Redirect::permanent(&https_target).into_response();
        attach_common_security_headers(resp.headers_mut(), &path, true);
        return resp;
    }

    // 2. Cookie CSRF guard on state-changing requests
    if let Err(reason) = verify_csrf_for_cookie_mutation(&method, &req_headers) {
        let mut resp = (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": reason })),
        )
            .into_response();
        attach_common_security_headers(resp.headers_mut(), &path, is_https);
        return resp;
    }

    // 3. Per-IP sliding-window rate limiting
    if let Some(bucket) = classify_rate_bucket(&method, &path) {
        let client_ip = extract_client_ip(&req_headers);
        if let Err(retry_after) = sec.limiter.check(&client_ip, bucket, now_secs()) {
            let mut resp = (
                StatusCode::TOO_MANY_REQUESTS,
                [(header::RETRY_AFTER, retry_after.to_string())],
                Json(serde_json::json!({
                    "error": "Too many requests. Please wait a moment and try again.",
                    "retryAfter": retry_after,
                })),
            )
                .into_response();
            attach_common_security_headers(resp.headers_mut(), &path, is_https);
            return resp;
        }
    }

    // 4. Execute route handler and attach standard security & CSP headers
    let mut resp = next.run(req).await;
    attach_common_security_headers(resp.headers_mut(), &path, is_https);
    resp
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::Body,
        http::Request,
        middleware,
        routing::{get, post},
        Router,
    };
    use flate2::{write::GzEncoder, Compression};
    use std::io::Write;
    use tower::ServiceExt;

    fn test_router(enforce_https: bool) -> Router {
        let sec = SecurityState {
            limiter: RateLimiter::new(60),
            enforce_https,
        };
        Router::new()
            .route("/", get(|| async { axum::response::Html("<html><body>SPA</body></html>") }))
            .route("/health", get(|| async { Json(serde_json::json!({ "ok": true })) }))
            .route("/auth/login", get(|| async { axum::response::Html("<html><body>Login</body></html>") }))
            .route(
                "/api/v1/auth/bnet/callback",
                get(|| async {
                    let nonce = "deadbeef01020304";
                    (
                        [(
                            header::CONTENT_SECURITY_POLICY,
                            build_nonce_html_csp(nonce, false),
                        )],
                        axum::response::Html(format!(
                            "<html><body><script nonce=\"{nonce}\">window.location.replace('/');</script></body></html>"
                        )),
                    )
                }),
            )
            .route(
                "/api/v1/db/comments",
                get(|| async { Json(serde_json::json!([])) })
                    .post(|| async { Json(serde_json::json!({ "ok": true })) }),
            )
            .layer(middleware::from_fn_with_state(sec, security_middleware))
            .layer(build_cors_layer())
    }

    #[tokio::test]
    async fn redirects_insecure_http_to_https_in_production_while_exempting_health_and_loopback() {
        let app = test_router(true);

        // 1. External HTTP request -> 308 Permanent Redirect to https:// + HSTS
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/forever/item/19019?tab=comments")
                    .header("host", "liteforge-market.fly.dev")
                    .header("x-forwarded-proto", "http")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(
            resp.headers().get(header::LOCATION).unwrap(),
            "https://liteforge-market.fly.dev/forever/item/19019?tab=comments"
        );
        assert_eq!(
            resp.headers().get(header::STRICT_TRANSPORT_SECURITY).unwrap(),
            HSTS_HEADER_VALUE
        );

        // 2. Internal Fly /health check over plain HTTP -> 200 OK (never redirect-loops health probe)
        let health_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .header("host", "172.19.0.2:8080")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(health_resp.status(), StatusCode::OK);

        // 3. Localhost development over HTTP -> 200 OK without forced HTTPS redirect
        let local_resp = app
            .oneshot(
                Request::builder()
                    .uri("/")
                    .header("host", "127.0.0.1:8080")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(local_resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn emits_strict_csp_hsts_and_hardening_headers_preserving_oauth_nonce_csp() {
        let app = test_router(false);

        // 1. Production SPA response
        let spa_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/")
                    .header("host", "liteforge-market.fly.dev")
                    .header("x-forwarded-proto", "https")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(spa_resp.status(), StatusCode::OK);
        let h = spa_resp.headers();
        let csp = h.get(header::CONTENT_SECURITY_POLICY).unwrap().to_str().unwrap();
        assert!(csp.contains("script-src 'self'"));
        assert!(!csp.contains("script-src 'self' 'unsafe-inline'"));
        assert!(csp.contains("style-src 'self' 'unsafe-inline'"));
        assert!(csp.contains("frame-ancestors 'none'"));
        assert!(csp.contains("upgrade-insecure-requests"));
        assert!(csp.contains("form-action 'self' https://oauth.battle.net https://*.battle.net"));
        assert_eq!(h.get(header::STRICT_TRANSPORT_SECURITY).unwrap(), HSTS_HEADER_VALUE);
        assert_eq!(h.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(), "nosniff");
        assert_eq!(h.get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
        assert_eq!(
            h.get(header::REFERRER_POLICY).unwrap(),
            "strict-origin-when-cross-origin"
        );
        assert!(h.contains_key("permissions-policy"));

        // 2. JSON API response gets locked-down `default-src 'none'` CSP
        let api_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/db/comments")
                    .header("host", "liteforge-market.fly.dev")
                    .header("x-forwarded-proto", "https")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            api_resp.headers().get(header::CONTENT_SECURITY_POLICY).unwrap(),
            API_CSP
        );

        // 3. OAuth callback HTML keeps its cryptographic per-response nonce CSP + `Cache-Control: no-store`
        let oauth_resp = app
            .oneshot(
                Request::builder()
                    .uri("/api/v1/auth/bnet/callback")
                    .header("host", "liteforge-market.fly.dev")
                    .header("x-forwarded-proto", "https")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let oauth_csp = oauth_resp
            .headers()
            .get(header::CONTENT_SECURITY_POLICY)
            .unwrap()
            .to_str()
            .unwrap();
        assert!(oauth_csp.contains("script-src 'nonce-deadbeef01020304'"));
        assert_eq!(
            oauth_resp.headers().get(header::CACHE_CONTROL).unwrap(),
            "no-store, no-cache, must-revalidate"
        );
    }

    #[tokio::test]
    async fn blocks_cross_site_csrf_cookie_mutations_while_allowing_same_origin_and_bearer() {
        let app = test_router(false);

        // 1. Cross-site Origin POST with Cookie: lf_session -> 403 Forbidden
        let evil_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/db/comments")
                    .header("host", "liteforge-market.fly.dev")
                    .header("x-forwarded-proto", "https")
                    .header("origin", "https://evil.example")
                    .header("cookie", "lf_session=lf_secret123")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(evil_resp.status(), StatusCode::FORBIDDEN);

        // 2. Sec-Fetch-Site: cross-site POST with Cookie: lf_session -> 403 Forbidden
        let sfs_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/db/comments")
                    .header("host", "liteforge-market.fly.dev")
                    .header("x-forwarded-proto", "https")
                    .header("sec-fetch-site", "cross-site")
                    .header("cookie", "lf_session=lf_secret123")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(sfs_resp.status(), StatusCode::FORBIDDEN);

        // 3. Same-origin POST with Cookie: lf_session -> 200 OK
        let ok_cookie_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/db/comments")
                    .header("host", "liteforge-market.fly.dev")
                    .header("x-forwarded-proto", "https")
                    .header("origin", "https://liteforge-market.fly.dev")
                    .header("sec-fetch-site", "same-origin")
                    .header("cookie", "lf_session=lf_secret123")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok_cookie_resp.status(), StatusCode::OK);

        // 4. Missing Origin/Referer/Sec-Fetch-Site on Cookie POST -> 403 Forbidden
        let bare_cookie_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/db/comments")
                    .header("host", "liteforge-market.fly.dev")
                    .header("x-forwarded-proto", "https")
                    .header("cookie", "lf_session=lf_secret123")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bare_cookie_resp.status(), StatusCode::FORBIDDEN);

        // 5. Desktop Authorization: Bearer POST -> 200 OK
        let ok_bearer_resp = app
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/db/comments")
                    .header("host", "liteforge-market.fly.dev")
                    .header("x-forwarded-proto", "https")
                    .header("authorization", "Bearer lf_desktop123")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok_bearer_resp.status(), StatusCode::OK);
    }

    #[test]
    fn sanitize_untrusted_html_blocks_xss_vectors_and_preserves_safe_markup() {
        let dirty = concat!(
            r#"<p>Hello <strong>World</strong></p>"#,
            r#"<script>alert(1)</script>"#,
            r#"<svg onload=alert(2)><circle/></svg>"#,
            r#"<img src="x" onError = "alert(3)" />"#,
            r#"<img src="https://cdn.example.com/a.png" alt="Icon" onclick="evil()" />"#,
            r#"<a href="java&#x09;script:alert(4)" onmouseover="evil()">Bad Link</a>"#,
            r#"<a href="data:text/html,<script>alert(5)</script>">Data Link</a>"#,
            r#"<a href="https://liteforge.gg/forever">Good Link</a>"#,
            r#"<details open ontoggle=alert(6)><summary>More</summary>Text</details>"#,
            r#"<base href="https://evil.example/"><meta http-equiv="refresh" content="0;url=https://evil.example">"#,
        );
        let clean = sanitize_untrusted_html(dirty);
        assert!(clean.contains("<p>Hello <strong>World</strong></p>"));
        assert!(clean.contains(r#"<img src="https://cdn.example.com/a.png" loading="lazy" alt="Icon" />"#));
        assert!(clean.contains(r#"<a href="https://liteforge.gg/forever" target="_blank" rel="noopener noreferrer">Good Link</a>"#));
        assert!(clean.contains("<details><summary>More</summary>Text</details>"));
        let low = clean.to_ascii_lowercase();
        assert!(!low.contains("script"));
        assert!(!low.contains("alert("));
        assert!(!low.contains("onerror"));
        assert!(!low.contains("onload"));
        assert!(!low.contains("onclick"));
        assert!(!low.contains("onmouseover"));
        assert!(!low.contains("ontoggle"));
        assert!(!low.contains("<svg"));
        assert!(!low.contains("<base"));
        assert!(!low.contains("<meta"));
        assert!(!low.contains("data:text/html"));
    }

    #[test]
    fn validates_return_to_and_escapes_script_json() {
        assert_eq!(validate_relative_return_to(Some("/forever/codex?q=lotus"), "/"), "/forever/codex?q=lotus");
        assert_eq!(validate_relative_return_to(Some("//evil.com/phish"), "/"), "/");
        assert_eq!(validate_relative_return_to(Some("/\\evil.com"), "/"), "/");
        assert_eq!(validate_relative_return_to(Some("https://evil.com"), "/"), "/");
        assert_eq!(validate_relative_return_to(Some("/?x=</script><script>"), "/"), "/");
        assert_eq!(validate_relative_return_to(Some("/a\r\nSet-Cookie: x=1"), "/"), "/");

        let escaped = escape_json_for_script_tag(r#""</script><script>alert(1)</script>""#);
        assert!(!escaped.contains("</script>"));
        assert!(escaped.contains("\\u003c/script\\u003e"));
    }

    #[test]
    fn enforces_per_ip_rate_limits_and_blocks_gzip_bombs() {
        let limiter = RateLimiter::new(60);
        for _ in 0..40 {
            assert!(limiter.check("203.0.113.9", RateBucket::AuthFlow, 1_000).is_ok());
        }
        let retry = limiter
            .check("203.0.113.9", RateBucket::AuthFlow, 1_015)
            .unwrap_err();
        assert_eq!(retry, 45);
        // Different IP unaffected
        assert!(limiter.check("203.0.113.10", RateBucket::AuthFlow, 1_015).is_ok());
        // Window reset after 60s
        assert!(limiter.check("203.0.113.9", RateBucket::AuthFlow, 1_061).is_ok());

        // Gzip bomb cap test: 2 MiB of zeros compresses to ~2 KiB, rejected by 64 KiB cap
        let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
        enc.write_all(&vec![b'A'; 2 * 1024 * 1024]).unwrap();
        let compressed = enc.finish().unwrap();
        assert!(compressed.len() < 16 * 1024);
        let headers = HeaderMap::new();
        let err = maybe_decompress_gzip_bounded(&headers, &compressed, 64 * 1024).unwrap_err();
        assert!(err.contains("exceeds"));
    }

    #[tokio::test]
    async fn enforces_2mib_default_body_limit_while_allowing_larger_ingest_routes() {
        use axum::{body::Bytes, extract::DefaultBodyLimit};

        let app = Router::new()
            .route(
                "/api/v1/db/comments",
                post(|_body: Bytes| async { StatusCode::OK }),
            )
            .route(
                "/api/v1/upload",
                post(|body: Bytes| async move { (StatusCode::OK, body.len().to_string()) })
                    .layer(DefaultBodyLimit::max(BATCH_INGEST_BODY_LIMIT)),
            )
            .layer(DefaultBodyLimit::max(DEFAULT_JSON_BODY_LIMIT));

        let payload_3mib = vec![b'x'; 3 * 1024 * 1024];

        // 3 MiB POST to normal JSON route -> 413 Payload Too Large
        let small_route_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/db/comments")
                    .body(Body::from(payload_3mib.clone()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(small_route_resp.status(), StatusCode::PAYLOAD_TOO_LARGE);

        // 3 MiB POST to batch ingest route -> 200 OK
        let ingest_route_resp = app
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/upload")
                    .body(Body::from(payload_3mib))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ingest_route_resp.status(), StatusCode::OK);
    }
}
