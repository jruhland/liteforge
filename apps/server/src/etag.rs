use axum::{
    body::{to_bytes, Body},
    extract::Request,
    http::{header, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use sha2::{Digest, Sha256};

const MAX_ETAG_BODY_BYTES: usize = 2 * 1024 * 1024;

/// Public API prefixes eligible for weak ETag generation & `304 Not Modified` validation.
fn is_cacheable_public_get(req: &Request) -> bool {
    if req.method() != Method::GET {
        return false;
    }
    let path = req.uri().path();
    path.starts_with("/api/v1/db/")
        || path.starts_with("/api/v1/addons/catalog")
        || path.starts_with("/api/v1/cf/")
        || path.starts_with("/api/v1/guilds/rankings")
        || path.starts_with("/api/v1/raids/public")
        || path.starts_with("/api/v1/logs/")
        || path.starts_with("/api/v1/armory/")
        || path.starts_with("/api/v1/config/")
        || path.starts_with("/api/v1/packs")
        || path.starts_with("/api/v1/guides")
}

/// Computes a fast weak ETag (`W/"<16-hex>"`) from SHA-256 of the response bytes.
pub fn compute_weak_etag(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(16);
    for b in &digest[..8] {
        hex.push_str(&format!("{:02x}", b));
    }
    format!("W/\"{}\"", hex)
}

fn etag_matches(if_none_match: &str, etag: &str) -> bool {
    let trimmed = if_none_match.trim();
    if trimmed == "*" {
        return true;
    }
    let norm = etag.strip_prefix("W/").unwrap_or(etag);
    trimmed.split(',').any(|cand| {
        let c = cand.trim();
        let c_norm = c.strip_prefix("W/").unwrap_or(c);
        c == etag || c_norm == norm
    })
}

/// Axum middleware that adds weak `ETag` headers and returns `304 Not Modified`
/// for matching `If-None-Match` requests on public GET JSON endpoints.
pub async fn etag_middleware(req: Request, next: Next) -> Response {
    if !is_cacheable_public_get(&req) {
        return next.run(req).await;
    }
    let if_none_match = req
        .headers()
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    let res = next.run(req).await;
    if res.status() != StatusCode::OK {
        return res;
    }
    if res.headers().contains_key(header::ETAG) || res.headers().contains_key(header::SET_COOKIE) {
        return res;
    }
    let is_json = res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|ct| ct.contains("application/json"))
        .unwrap_or(false);
    if !is_json {
        return res;
    }

    let (mut parts, body) = res.into_parts();
    let bytes = match to_bytes(body, MAX_ETAG_BODY_BYTES).await {
        Ok(b) => b,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };

    let etag = compute_weak_etag(&bytes);
    if let Some(inm) = if_none_match.as_deref() {
        if etag_matches(inm, &etag) {
            let mut r = StatusCode::NOT_MODIFIED.into_response();
            if let Ok(hv) = header::HeaderValue::from_str(&etag) {
                r.headers_mut().insert(header::ETAG, hv);
            }
            if let Some(cc) = parts.headers.get(header::CACHE_CONTROL) {
                r.headers_mut().insert(header::CACHE_CONTROL, cc.clone());
            }
            return r;
        }
    }

    if let Ok(hv) = header::HeaderValue::from_str(&etag) {
        parts.headers.insert(header::ETAG, hv);
    }
    Response::from_parts(parts, Body::from(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weak_etag_and_match_work() {
        let tag = compute_weak_etag(br#"{"ok":true}"#);
        assert!(tag.starts_with("W/\""));
        assert!(etag_matches(&tag, &tag));
        assert!(etag_matches(&tag[2..], &tag));
        assert!(etag_matches("*", &tag));
        assert!(!etag_matches("W/\"0000000000000000\"", &tag));
    }
}
