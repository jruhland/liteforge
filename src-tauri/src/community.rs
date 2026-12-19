use crate::guide::{GuideService, BUILTIN_LEVELING_PACK_ID};
use crate::models::{
    BnetPollPayload, CommunityPackDetailPayload, CommunityPackListPayload, CommunityPackSummary,
    CustomAddonPack, ExportedAddonEntry, ExportedAddonPack, LevelingPackSummary,
    LiteForgeAuthSession, LiteForgeAuthStatus, LiteForgeAuthUser, StartBnetOAuthPayload,
    WowClient, WowFlavor, DEFAULT_MARKET_SERVER_URL,
};
use crate::store::Store;
use reqwest::Client;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use url::Url;

static NONCE_COUNTER: AtomicU64 = AtomicU64::new(1);
const DESKTOP_OAUTH_TTL_SECS: u64 = 600;

struct ActiveDesktopOAuth {
    state_nonce: String,
    status: String,
    error: Option<String>,
    expires_at: u64,
    cancel_tx: Option<tokio::sync::oneshot::Sender<()>>,
}

#[derive(Clone, Default)]
pub struct DesktopOAuthService {
    inner: Arc<Mutex<Option<ActiveDesktopOAuth>>>,
}

impl DesktopOAuthService {
    pub fn new() -> Self {
        Self::default()
    }
}

fn generate_nonce_hex() -> String {
    let mut hasher = Sha256::new();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    hasher.update(nanos.to_le_bytes());
    hasher.update(std::process::id().to_le_bytes());
    hasher.update(NONCE_COUNTER.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    #[cfg(unix)]
    {
        use std::io::Read;
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            let mut buf = [0u8; 24];
            if f.read_exact(&mut buf).is_ok() {
                hasher.update(buf);
            }
        }
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(48);
    for b in &digest[..24] {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

fn url_encode_param(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 12);
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn effective_server_url(store: &Store) -> String {
    let cfg = store.load_config();
    cfg.market_server_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_MARKET_SERVER_URL)
        .trim_end_matches('/')
        .to_string()
}

pub fn flavor_to_wire(flavor: WowFlavor) -> &'static str {
    match flavor {
        WowFlavor::Retail => "retail",
        WowFlavor::Classic => "classic",
        WowFlavor::ClassicEra => "classic_era",
        WowFlavor::ClassicAnniversary => "classic_anniversary",
        WowFlavor::Forever => "forever",
        WowFlavor::RetailPtr => "retail_ptr",
        WowFlavor::RetailBeta => "retail_beta",
        WowFlavor::ClassicPtr => "classic_ptr",
        WowFlavor::Unknown => "unknown",
    }
}

pub fn wire_to_flavor(wire: &str) -> WowFlavor {
    match wire.trim().to_ascii_lowercase().as_str() {
        "retail" => WowFlavor::Retail,
        "classic" => WowFlavor::Classic,
        "classic_era" => WowFlavor::ClassicEra,
        "classic_anniversary" => WowFlavor::ClassicAnniversary,
        "forever" => WowFlavor::Forever,
        "retail_ptr" => WowFlavor::RetailPtr,
        "retail_beta" => WowFlavor::RetailBeta,
        "classic_ptr" => WowFlavor::ClassicPtr,
        _ => WowFlavor::Forever,
    }
}

async fn extract_server_error(resp: reqwest::Response, fallback_prefix: &str) -> String {
    let status = resp.status();
    if let Ok(val) = resp.json::<serde_json::Value>().await {
        if let Some(err) = val.get("error").and_then(|v| v.as_str()) {
            return err.to_string();
        }
    }
    format!("{} (HTTP {})", fallback_prefix, status.as_u16())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteAuthConfig {
    bnet_configured: bool,
    #[serde(default)]
    login_url: String,
    callback_url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteExchangeResponse {
    token: String,
    user: LiteForgeAuthUser,
}

pub async fn get_auth_status(http: &Client, store: &Store, verify: bool) -> LiteForgeAuthStatus {
    let server_url = effective_server_url(store);
    let mut cfg = store.load_config();

    let mut server_bnet_configured = false;
    let mut login_url = format!("{}/auth/login", server_url);
    let mut callback_url = format!("{}/api/v1/auth/bnet/callback", server_url);

    if let Ok(resp) = http
        .get(format!("{}/api/v1/auth/config", server_url))
        .timeout(Duration::from_secs(6))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(rc) = resp.json::<RemoteAuthConfig>().await {
                server_bnet_configured = rc.bnet_configured;
                if !rc.login_url.is_empty() {
                    login_url = rc.login_url;
                }
                callback_url = rc.callback_url;
            }
        }
    }

    if verify {
        if let Some(sess) = cfg.auth_session.clone() {
            if let Ok(resp) = http
                .get(format!("{}/api/v1/auth/me", server_url))
                .header("Authorization", format!("Bearer {}", sess.token))
                .timeout(Duration::from_secs(6))
                .send()
                .await
            {
                if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
                    cfg.auth_session = None;
                    let _ = store.save_config(&cfg);
                } else if resp.status().is_success() {
                    if let Ok(fresh_user) = resp.json::<LiteForgeAuthUser>().await {
                        cfg.auth_session = Some(LiteForgeAuthSession {
                            token: sess.token,
                            user: fresh_user,
                            logged_in_at: sess.logged_in_at,
                        });
                        let _ = store.save_config(&cfg);
                    }
                }
            }
        }
    }

    let user = cfg.auth_session.as_ref().map(|s| s.user.clone());
    LiteForgeAuthStatus {
        logged_in: user.is_some(),
        user,
        server_url,
        server_bnet_configured,
        login_url,
        callback_url,
    }
}

pub async fn exchange_code_and_save_session(
    http: &Client,
    store: &Store,
    code: &str,
) -> Result<LiteForgeAuthStatus, String> {
    let clean_code = code.trim();
    if clean_code.is_empty() {
        return Err("Missing authorization exchange code.".to_string());
    }
    let server_url = effective_server_url(store);
    let resp = http
        .post(format!("{}/api/v1/auth/exchange", server_url))
        .json(&serde_json::json!({ "code": clean_code }))
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| format!("Failed exchanging Battle.net sign-in code: {}", e))?;

    if !resp.status().is_success() {
        return Err(extract_server_error(resp, "Battle.net sign-in exchange failed").await);
    }

    let exchanged: RemoteExchangeResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid exchange response: {}", e))?;

    let mut cfg = store.load_config();
    cfg.auth_session = Some(LiteForgeAuthSession {
        token: exchanged.token,
        user: exchanged.user,
        logged_in_at: now_unix(),
    });
    store.save_config(&cfg)?;
    Ok(get_auth_status(http, store, false).await)
}

fn render_desktop_callback_html(ok: bool, title: &str, detail: &str) -> String {
    let accent = if ok { "#34d399" } else { "#f87171" };
    let badge = if ok { "LiteForge Connected" } else { "Sign-In Error" };
    let esc = |s: &str| -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let close_script = if ok {
        "<script>setTimeout(function(){ try { window.close(); } catch (_) {} }, 900);</script>"
    } else {
        ""
    };
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"/><title>LiteForge — {t}</title>\
         <style>body{{margin:0;min-height:100vh;display:grid;place-items:center;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;background:#09090b;color:#f4f4f5}}\
         .card{{max-width:430px;padding:30px 26px;border-radius:14px;background:#111218;border:1px solid rgba(255,255,255,.1);text-align:center;box-shadow:0 20px 50px rgba(0,0,0,.6)}}\
         .pill{{display:inline-block;padding:4px 12px;border-radius:999px;font-size:12px;font-weight:700;color:{a};border:1px solid {a}55;background:{a}18;margin-bottom:14px}}\
         h1{{margin:0 0 10px;font-size:21px}}p{{margin:0;color:#a1a1aa;font-size:14px;line-height:1.55}}</style></head>\
         <body><div class=\"card\"><div class=\"pill\">{b}</div><h1>{t}</h1><p>{d}</p></div>{cs}</body></html>",
        a = accent,
        b = badge,
        t = esc(title),
        d = esc(detail),
        cs = close_script
    )
}

async fn write_http_html_response(stream: &mut tokio::net::TcpStream, html: &str) {
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{}",
        html.len(),
        html
    );
    let _ = stream.write_all(resp.as_bytes()).await;
    let _ = stream.flush().await;
}

/// Starts Battle.net login on our hosted server page (`/auth/login`), passing the Desktop App's
/// own ephemeral loopback callback URL (`http://127.0.0.1:<port>/auth/callback`).
pub async fn start_bnet_oauth<F>(
    oauth_svc: &DesktopOAuthService,
    http: &Client,
    store: &Store,
    on_complete: F,
) -> Result<StartBnetOAuthPayload, String>
where
    F: Fn(LiteForgeAuthStatus) + Send + Sync + 'static,
{
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("Failed binding local OAuth callback listener: {}", e))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Failed reading local callback port: {}", e))?
        .port();

    let app_callback_url = format!("http://127.0.0.1:{}/auth/callback", port);
    let state_nonce = generate_nonce_hex();

    let server_url = effective_server_url(store);
    let login_url = format!(
        "{}/auth/login?app_callback={}&state={}",
        server_url,
        url_encode_param(&app_callback_url),
        url_encode_param(&state_nonce),
    );

    let (cancel_tx, mut cancel_rx) = tokio::sync::oneshot::channel::<()>();
    let now = now_unix();
    let expires_at = now + DESKTOP_OAUTH_TTL_SECS;

    {
        let mut guard = oauth_svc.inner.lock().unwrap();
        if let Some(mut prev) = guard.take() {
            if let Some(tx) = prev.cancel_tx.take() {
                let _ = tx.send(());
            }
        }
        *guard = Some(ActiveDesktopOAuth {
            state_nonce: state_nonce.clone(),
            status: "pending".to_string(),
            error: None,
            expires_at,
            cancel_tx: Some(cancel_tx),
        });
    }

    let svc_clone = oauth_svc.clone();
    let http_clone = http.clone();
    let store_clone = store.clone();
    let expected_state = state_nonce.clone();

    tokio::spawn(async move {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(DESKTOP_OAUTH_TTL_SECS);
        loop {
            let accept_res = tokio::select! {
                _ = &mut cancel_rx => break,
                res = tokio::time::timeout_at(deadline, listener.accept()) => res,
            };

            let Ok(Ok((mut stream, _))) = accept_res else {
                let mut guard = svc_clone.inner.lock().unwrap();
                if let Some(cur) = guard.as_mut().filter(|c| c.state_nonce == expected_state) {
                    if cur.status == "pending" {
                        cur.status = "expired".to_string();
                        cur.error = Some("Battle.net sign-in timed out.".to_string());
                    }
                }
                break;
            };

            let mut buf = [0u8; 8192];
            let Ok(Ok(n)) =
                tokio::time::timeout(Duration::from_secs(4), stream.read(&mut buf)).await
            else {
                continue;
            };
            if n == 0 {
                continue;
            }
            let req_text = String::from_utf8_lossy(&buf[..n]);
            let first_line = req_text.lines().next().unwrap_or("");
            let path_and_query = first_line.split_whitespace().nth(1).unwrap_or("/");

            if path_and_query.starts_with("/favicon.ico") {
                let _ = stream
                    .write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
                    .await;
                continue;
            }
            if !path_and_query.starts_with("/auth/callback") {
                let _ = stream
                    .write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n")
                    .await;
                continue;
            }

            let Ok(parsed_url) = Url::parse(&format!("http://127.0.0.1{}", path_and_query)) else {
                continue;
            };
            let mut got_code: Option<String> = None;
            let mut got_state: Option<String> = None;
            let mut got_error: Option<String> = None;
            for (k, v) in parsed_url.query_pairs() {
                match k.as_ref() {
                    "code" if !v.trim().is_empty() => got_code = Some(v.trim().to_string()),
                    "state" if !v.trim().is_empty() => got_state = Some(v.trim().to_string()),
                    "error" if !v.trim().is_empty() => got_error = Some(v.trim().to_string()),
                    _ => {}
                }
            }

            if got_state.as_deref() != Some(expected_state.as_str()) {
                let html = render_desktop_callback_html(
                    false,
                    "State Mismatch",
                    "This Battle.net sign-in callback did not match the active LiteForge session. Please start sign-in again from LiteForge.",
                );
                write_http_html_response(&mut stream, &html).await;
                continue;
            }

            if let Some(err_msg) = got_error {
                let html = render_desktop_callback_html(
                    false,
                    "Battle.net Sign-In Cancelled",
                    &err_msg,
                );
                write_http_html_response(&mut stream, &html).await;
                let mut guard = svc_clone.inner.lock().unwrap();
                if let Some(cur) = guard.as_mut().filter(|c| c.state_nonce == expected_state) {
                    cur.status = "error".to_string();
                    cur.error = Some(err_msg);
                }
                break;
            }

            if let Some(code) = got_code {
                match exchange_code_and_save_session(&http_clone, &store_clone, &code).await {
                    Ok(auth_status) => {
                        let tag = auth_status
                            .user
                            .as_ref()
                            .map(|u| u.battletag.as_str())
                            .unwrap_or("Battle.net Account");
                        let html = render_desktop_callback_html(
                            true,
                            &format!("Signed in as {}", tag),
                            "LiteForge is now linked to your Battle.net account. You can close this browser tab.",
                        );
                        write_http_html_response(&mut stream, &html).await;
                        {
                            let mut guard = svc_clone.inner.lock().unwrap();
                            if let Some(cur) =
                                guard.as_mut().filter(|c| c.state_nonce == expected_state)
                            {
                                cur.status = "complete".to_string();
                                cur.error = None;
                            }
                        }
                        on_complete(auth_status);
                        break;
                    }
                    Err(e) => {
                        let html = render_desktop_callback_html(false, "Sign-In Failed", &e);
                        write_http_html_response(&mut stream, &html).await;
                        let mut guard = svc_clone.inner.lock().unwrap();
                        if let Some(cur) =
                            guard.as_mut().filter(|c| c.state_nonce == expected_state)
                        {
                            cur.status = "error".to_string();
                            cur.error = Some(e);
                        }
                        break;
                    }
                }
            }
        }
    });

    Ok(StartBnetOAuthPayload {
        authorize_url: login_url,
        poll_token: state_nonce,
        callback_url: app_callback_url,
        expires_in: DESKTOP_OAUTH_TTL_SECS,
    })
}

pub async fn complete_deeplink_oauth_callback(
    oauth_svc: &DesktopOAuthService,
    http: &Client,
    store: &Store,
    code: Option<&str>,
    state_param: Option<&str>,
    error_param: Option<&str>,
) -> Result<LiteForgeAuthStatus, String> {
    if let Some(err) = error_param.filter(|s| !s.trim().is_empty()) {
        let mut guard = oauth_svc.inner.lock().unwrap();
        if let Some(cur) = guard.as_mut() {
            cur.status = "error".to_string();
            cur.error = Some(err.to_string());
        }
        return Err(err.to_string());
    }
    if let Some(st) = state_param.filter(|s| !s.trim().is_empty()) {
        let guard = oauth_svc.inner.lock().unwrap();
        if let Some(cur) = guard.as_ref() {
            if cur.state_nonce != st {
                return Err("Battle.net sign-in state did not match active session.".to_string());
            }
        }
    }
    let Some(c) = code.filter(|s| !s.trim().is_empty()) else {
        return Err("Missing Battle.net callback code.".to_string());
    };
    let status = exchange_code_and_save_session(http, store, c).await?;
    {
        let mut guard = oauth_svc.inner.lock().unwrap();
        if let Some(mut cur) = guard.take() {
            if let Some(tx) = cur.cancel_tx.take() {
                let _ = tx.send(());
            }
        }
    }
    Ok(status)
}

pub async fn poll_bnet_oauth(
    oauth_svc: &DesktopOAuthService,
    http: &Client,
    store: &Store,
    poll_token: &str,
) -> Result<BnetPollPayload, String> {
    let now = now_unix();
    let snap = {
        let mut guard = oauth_svc.inner.lock().unwrap();
        match guard.as_mut() {
            Some(cur) if cur.state_nonce == poll_token.trim() => {
                if cur.status == "pending" && cur.expires_at < now {
                    cur.status = "expired".to_string();
                    cur.error = Some("Battle.net sign-in session expired.".to_string());
                }
                Some((cur.status.clone(), cur.error.clone()))
            }
            _ => None,
        }
    };

    let Some((status, error)) = snap else {
        // If session was already completed by deep-link, check if store is now logged in!
        let auth = get_auth_status(http, store, false).await;
        if auth.logged_in {
            return Ok(BnetPollPayload {
                status: "complete".into(),
                auth: Some(auth),
                error: None,
            });
        }
        return Ok(BnetPollPayload {
            status: "expired".into(),
            auth: None,
            error: Some("Battle.net sign-in session expired.".into()),
        });
    };

    if status == "complete" {
        let auth = get_auth_status(http, store, false).await;
        return Ok(BnetPollPayload {
            status: "complete".into(),
            auth: Some(auth),
            error: None,
        });
    }

    Ok(BnetPollPayload {
        status,
        auth: None,
        error,
    })
}

pub fn cancel_bnet_oauth(oauth_svc: &DesktopOAuthService) {
    let mut guard = oauth_svc.inner.lock().unwrap();
    if let Some(mut cur) = guard.take() {
        if let Some(tx) = cur.cancel_tx.take() {
            let _ = tx.send(());
        }
    }
}

pub async fn logout_account(http: &Client, store: &Store) -> Result<LiteForgeAuthStatus, String> {
    let server_url = effective_server_url(store);
    let mut cfg = store.load_config();
    if let Some(sess) = cfg.auth_session.take() {
        let _ = http
            .post(format!("{}/api/v1/auth/logout", server_url))
            .header("Authorization", format!("Bearer {}", sess.token))
            .timeout(std::time::Duration::from_secs(5))
            .send()
            .await;
        store.save_config(&cfg)?;
    }
    Ok(get_auth_status(http, store, false).await)
}

pub async fn build_authenticated_web_url(
    http: &Client,
    store: &Store,
    rel_path: Option<&str>,
) -> String {
    let server_url = effective_server_url(store);
    let path = rel_path
        .map(str::trim)
        .filter(|s| s.starts_with('/'))
        .unwrap_or("/");
    let base_dest = format!("{}{}", server_url, path);

    let Some(sess) = store.load_config().auth_session else {
        return base_dest;
    };
    if sess.token.trim().is_empty() {
        return base_dest;
    }

    #[derive(Deserialize)]
    struct HandoffResp {
        code: String,
    }

    if let Ok(resp) = http
        .post(format!("{}/api/v1/auth/web-handoff", server_url))
        .bearer_auth(sess.token.trim())
        .timeout(std::time::Duration::from_secs(4))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(h) = resp.json::<HandoffResp>().await {
                let sep = if base_dest.contains('?') { '&' } else { '?' };
                return format!("{}{}auth_code={}", base_dest, sep, url_encode_param(&h.code));
            }
        }
    }
    base_dest
}

fn require_auth_session(store: &Store) -> Result<LiteForgeAuthSession, String> {
    store
        .load_config()
        .auth_session
        .ok_or_else(|| "Sign in with Battle.net first to upload or manage packs on the server.".to_string())
}

// ============================================================================
// Community Packs Discovery, Upload, Pull-Down & Deletion
// ============================================================================

pub async fn search_community_packs(
    http: &Client,
    store: &Store,
    kind: Option<String>,
    flavor: Option<String>,
    faction: Option<String>,
    query: String,
    sort: String,
    mine_only: bool,
) -> Result<CommunityPackListPayload, String> {
    let server_url = effective_server_url(store);
    let cfg = store.load_config();

    let mut params: Vec<(&str, String)> = Vec::new();
    if let Some(k) = kind.filter(|s| !s.trim().is_empty() && s != "all") {
        params.push(("kind", k));
    }
    if let Some(fl) = flavor.filter(|s| !s.trim().is_empty() && s != "all") {
        params.push(("flavor", fl));
    }
    if let Some(fac) = faction.filter(|s| !s.trim().is_empty() && s != "all") {
        params.push(("faction", fac));
    }
    if !query.trim().is_empty() {
        params.push(("q", query.trim().to_string()));
    }
    if !sort.trim().is_empty() {
        params.push(("sort", sort));
    }
    if mine_only {
        params.push(("mine", "true".to_string()));
    }
    params.push(("limit", "60".to_string()));

    let mut req = http
        .get(format!("{}/api/v1/packs", server_url))
        .query(&params);
    if let Some(sess) = &cfg.auth_session {
        req = req.header("Authorization", format!("Bearer {}", sess.token));
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Could not reach LiteForge pack directory: {}", e))?;
    if !resp.status().is_success() {
        return Err(extract_server_error(resp, "Failed searching community packs").await);
    }

    resp.json::<CommunityPackListPayload>()
        .await
        .map_err(|e| format!("Invalid pack search response: {}", e))
}

pub async fn fetch_community_pack(
    http: &Client,
    store: &Store,
    pack_id: &str,
    preview: bool,
) -> Result<CommunityPackDetailPayload, String> {
    let server_url = effective_server_url(store);
    let cfg = store.load_config();
    let mut req = http.get(format!("{}/api/v1/packs/{}", server_url, pack_id.trim()));
    if preview {
        req = req.query(&[("preview", "true")]);
    }
    if let Some(sess) = &cfg.auth_session {
        req = req.header("Authorization", format!("Bearer {}", sess.token));
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Failed downloading community pack: {}", e))?;
    if !resp.status().is_success() {
        return Err(extract_server_error(resp, "Failed downloading pack").await);
    }

    resp.json::<CommunityPackDetailPayload>()
        .await
        .map_err(|e| format!("Invalid community pack response: {}", e))
}

pub async fn publish_addon_pack(
    http: &Client,
    store: &Store,
    local_pack_id: Option<String>,
    server_pack_id: Option<String>,
    name: String,
    tagline: String,
    description: String,
    flavor: WowFlavor,
    version: String,
    tags: Vec<String>,
    addons: Vec<ExportedAddonEntry>,
) -> Result<CommunityPackSummary, String> {
    let sess = require_auth_session(store)?;
    if addons.is_empty() {
        return Err("Select at least 1 addon to publish.".to_string());
    }
    let server_url = effective_server_url(store);
    let wire_flavor = flavor_to_wire(flavor);

    let export_payload = ExportedAddonPack {
        version: 1,
        flavor,
        name: Some(name.clone()),
        tagline: Some(tagline.clone()),
        addons: addons.clone(),
    };

    let resp = http
        .post(format!("{}/api/v1/packs", server_url))
        .header("Authorization", format!("Bearer {}", sess.token))
        .json(&serde_json::json!({
            "id": server_pack_id,
            "kind": "addon",
            "name": name,
            "tagline": tagline,
            "description": description,
            "flavor": wire_flavor,
            "faction": "all",
            "version": version,
            "tags": tags,
            "payload": export_payload,
        }))
        .send()
        .await
        .map_err(|e| format!("Failed uploading addon pack: {}", e))?;

    if !resp.status().is_success() {
        return Err(extract_server_error(resp, "Server rejected addon pack upload").await);
    }

    let summary: CommunityPackSummary = resp
        .json()
        .await
        .map_err(|e| format!("Invalid upload response: {}", e))?;

    // Link or create local CustomAddonPack in AppConfig so future updates overwrite in place
    let mut cfg = store.load_config();
    if let Some(lid) = local_pack_id.as_deref() {
        if let Some(existing) = cfg.custom_packs.iter_mut().find(|p| p.id == lid) {
            existing.server_id = Some(summary.id.clone());
            existing.author = Some(summary.author_name.clone());
            existing.version = Some(summary.version.clone());
            existing.tags = summary.tags.clone();
            existing.downloads = Some(summary.downloads.max(0) as u64);
            existing.updated_at = Some(summary.updated_at.max(0) as u64);
            let _ = store.save_config(&cfg);
        }
    }

    Ok(summary)
}

pub async fn pull_community_addon_pack(
    http: &Client,
    store: &Store,
    server_pack_id: &str,
) -> Result<CustomAddonPack, String> {
    let detail = fetch_community_pack(http, store, server_pack_id, false).await?;
    if detail.pack.kind != "addon" {
        return Err("That community pack is not an Addon Pack.".to_string());
    }
    let parsed: ExportedAddonPack = serde_json::from_value(detail.payload)
        .map_err(|e| format!("Invalid addon pack payload: {}", e))?;
    if parsed.addons.is_empty() {
        return Err("Downloaded addon pack contains no addons.".to_string());
    }

    let mut cfg = store.load_config();
    let local_id = cfg
        .custom_packs
        .iter()
        .find(|p| p.server_id.as_deref() == Some(detail.pack.id.as_str()))
        .map(|p| p.id.clone())
        .unwrap_or_else(|| format!("community-{}", detail.pack.id));

    let custom = CustomAddonPack {
        id: local_id.clone(),
        name: detail.pack.name.clone(),
        tagline: detail.pack.tagline.clone(),
        flavor: wire_to_flavor(&detail.pack.flavor),
        addons: parsed.addons,
        server_id: Some(detail.pack.id),
        author: Some(detail.pack.author_name),
        version: Some(detail.pack.version),
        tags: detail.pack.tags,
        downloads: Some(detail.pack.downloads.max(0) as u64),
        updated_at: Some(detail.pack.updated_at.max(0) as u64),
    };

    if let Some(existing) = cfg.custom_packs.iter_mut().find(|p| p.id == local_id) {
        *existing = custom.clone();
    } else {
        cfg.custom_packs.insert(0, custom.clone());
    }
    store.save_config(&cfg)?;
    Ok(custom)
}

pub async fn publish_leveling_pack(
    http: &Client,
    store: &Store,
    guide: &GuideService,
    local_pack_id: String,
    name: String,
    tagline: String,
    description: String,
    flavor: String,
    faction: String,
    version: String,
    tags: Vec<String>,
) -> Result<CommunityPackSummary, String> {
    let sess = require_auth_session(store)?;
    let mut pack_file = guide.read_pack_file(store, Some(&local_pack_id))?;

    pack_file.pack.name = name.trim().to_string();
    pack_file.pack.tagline = tagline.trim().to_string();
    pack_file.pack.description = description.trim().to_string();
    pack_file.pack.flavor = flavor.trim().to_string();
    pack_file.pack.faction = faction.trim().to_string();
    pack_file.pack.version = version.trim().to_string();
    pack_file.pack.tags = tags.clone();
    pack_file.pack.author = sess.user.battletag.clone();
    pack_file.dataset.title = pack_file.pack.name.clone();

    let server_id = if local_pack_id == BUILTIN_LEVELING_PACK_ID {
        None
    } else {
        pack_file.pack.server_id.clone()
    };

    let server_url = effective_server_url(store);
    let resp = http
        .post(format!("{}/api/v1/packs", server_url))
        .header("Authorization", format!("Bearer {}", sess.token))
        .json(&serde_json::json!({
            "id": server_id,
            "kind": "leveling",
            "name": pack_file.pack.name,
            "tagline": pack_file.pack.tagline,
            "description": pack_file.pack.description,
            "flavor": pack_file.pack.flavor,
            "faction": pack_file.pack.faction,
            "version": pack_file.pack.version,
            "tags": tags,
            "payload": pack_file,
        }))
        .send()
        .await
        .map_err(|e| format!("Failed uploading leveling pack: {}", e))?;

    if !resp.status().is_success() {
        return Err(extract_server_error(resp, "Server rejected leveling pack upload").await);
    }

    let summary: CommunityPackSummary = resp
        .json()
        .await
        .map_err(|e| format!("Invalid upload response: {}", e))?;

    let _ = guide.update_local_pack_server_meta(
        store,
        &local_pack_id,
        &summary.id,
        &summary.author_name,
        &summary.version,
        &summary.name,
        &summary.tagline,
        &summary.description,
        &summary.flavor,
        &summary.faction,
        &summary.tags,
    );

    Ok(summary)
}

pub async fn pull_community_leveling_pack(
    http: &Client,
    store: &Store,
    guide: &GuideService,
    client: Option<&WowClient>,
    server_pack_id: &str,
    activate: bool,
) -> Result<LevelingPackSummary, String> {
    let detail = fetch_community_pack(http, store, server_pack_id, false).await?;
    if detail.pack.kind != "leveling" {
        return Err("That community pack is not a Leveling Pack.".to_string());
    }

    let raw = serde_json::to_string(&detail.payload)
        .map_err(|e| format!("Failed decoding leveling pack payload: {}", e))?;
    let mut file = GuideService::parse_leveling_pack_input(&raw)?;

    file.pack.id = detail.pack.id.clone();
    file.pack.server_id = Some(detail.pack.id);
    file.pack.name = detail.pack.name;
    file.pack.tagline = detail.pack.tagline;
    file.pack.description = detail.pack.description;
    file.pack.flavor = detail.pack.flavor;
    file.pack.faction = detail.pack.faction;
    file.pack.version = detail.pack.version;
    file.pack.tags = detail.pack.tags;
    file.pack.author = detail.pack.author_name;

    guide.save_leveling_pack_file(store, client, file, activate)
}

pub async fn delete_server_pack(
    http: &Client,
    store: &Store,
    server_pack_id: &str,
) -> Result<(), String> {
    let sess = require_auth_session(store)?;
    let server_url = effective_server_url(store);
    let resp = http
        .delete(format!("{}/api/v1/packs/{}", server_url, server_pack_id.trim()))
        .header("Authorization", format!("Bearer {}", sess.token))
        .send()
        .await
        .map_err(|e| format!("Failed contacting server: {}", e))?;

    if !resp.status().is_success() {
        return Err(extract_server_error(resp, "Failed deleting pack from server").await);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn leveling_pack_json_and_lfg1_share_code_roundtrip_with_companion_sync() {
        let tmp = tempdir().unwrap();
        let store = Store::with_dir(tmp.path().to_path_buf());
        let svc = GuideService::new(&store);

        // Export built-in Forever 1-60 pack as clean JSON
        let exported_json = svc.export_pack_json(&store, None).unwrap();
        assert!(exported_json.contains("\"format\": \"liteforge-leveling-pack\""));
        assert!(exported_json.contains("Mount Hyjal"));

        // Customize it externally and import + activate
        let mut parsed = GuideService::parse_leveling_pack_input(&exported_json).unwrap();
        parsed.pack.id = "speedrun-fork".to_string();
        parsed.pack.name = "My Custom Hyjal Speedrun".to_string();
        parsed.dataset.title = "My Custom Hyjal Speedrun".to_string();
        parsed.dataset.steps.truncate(25);

        let custom_json = serde_json::to_string(&parsed).unwrap();
        let saved = svc
            .import_pack_input(&store, None, &custom_json, true)
            .unwrap();
        assert_eq!(saved.name, "My Custom Hyjal Speedrun");
        assert_eq!(saved.step_count, 25);
        assert!(saved.is_active);
        assert_eq!(svc.get_dataset().0.steps.len(), 25);

        // Encode LFG1: compressed share code and parse back
        let share_code = svc
            .encode_pack_share_code(&store, Some(&saved.id))
            .unwrap();
        assert!(share_code.starts_with("LFG1:"));
        let reparsed = GuideService::parse_leveling_pack_input(&share_code).unwrap();
        assert_eq!(reparsed.pack.name, "My Custom Hyjal Speedrun");
        assert_eq!(reparsed.dataset.steps.len(), 25);

        // Delete custom pack falls back cleanly to Official built-in pack
        let after_del = svc.delete_local_pack(&store, None, &saved.id).unwrap();
        assert_eq!(after_del.active_pack_id, BUILTIN_LEVELING_PACK_ID);
        assert!(svc.get_dataset().0.steps.len() > 2000);
    }

    #[tokio::test]
    async fn desktop_callback_url_exchanges_server_code_and_persists_bnet_session() {
        // Spin up a mock LiteForge server answering `/api/v1/auth/exchange` and `/api/v1/auth/config`
        let mock_server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mock_port = mock_server.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = mock_server.accept().await {
                let mut buf = [0u8; 4096];
                let Ok(n) = sock.read(&mut buf).await else {
                    continue;
                };
                let req = String::from_utf8_lossy(&buf[..n]);
                let body = if req.starts_with("POST /api/v1/auth/exchange") {
                    r#"{"token":"lf_tok_abc123","user":{"id":42,"bnetSub":"sub42","battletag":"Thrall#1337","createdAt":1700000000}}"#
                } else {
                    r#"{"bnetConfigured":true,"loginUrl":"http://127.0.0.1/auth/login","callbackUrl":"http://127.0.0.1/api/v1/auth/bnet/callback"}"#
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        });

        let tmp = tempdir().unwrap();
        let store = Store::with_dir(tmp.path().to_path_buf());
        let mut cfg = store.load_config();
        cfg.market_server_url = Some(format!("http://127.0.0.1:{}", mock_port));
        store.save_config(&cfg).unwrap();

        let http = Client::new();
        let oauth_svc = DesktopOAuthService::new();
        let (done_tx, done_rx) = tokio::sync::oneshot::channel();
        let done_tx_mutex = Arc::new(Mutex::new(Some(done_tx)));

        let started = start_bnet_oauth(&oauth_svc, &http, &store, move |st| {
            if let Some(tx) = done_tx_mutex.lock().unwrap().take() {
                let _ = tx.send(st);
            }
        })
        .await
        .unwrap();

        assert!(started.authorize_url.contains("/auth/login?app_callback="));
        assert!(started.callback_url.starts_with("http://127.0.0.1:"));

        // Simulate server redirecting user's browser back to the Desktop App's own callback URL
        let browser_cb = format!(
            "{}?code=lfc_single_use_999&state={}",
            started.callback_url, started.poll_token
        );
        let cb_resp = http.get(&browser_cb).send().await.unwrap();
        assert!(cb_resp.status().is_success());
        let html = cb_resp.text().await.unwrap();
        assert!(html.contains("Thrall#1337"));

        let completed_status = tokio::time::timeout(Duration::from_secs(3), done_rx)
            .await
            .unwrap()
            .unwrap();
        assert!(completed_status.logged_in);
        assert_eq!(completed_status.user.unwrap().battletag, "Thrall#1337");

        let polled = poll_bnet_oauth(&oauth_svc, &http, &store, &started.poll_token)
            .await
            .unwrap();
        assert_eq!(polled.status, "complete");
    }
}
