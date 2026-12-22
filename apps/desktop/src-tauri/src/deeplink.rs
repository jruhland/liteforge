use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeepLinkInstall {
    pub addon_id: String,
    pub file_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeepLinkAuthCallback {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeepLinkGuidePack {
    pub pack: String,
    pub flavor: Option<String>,
}

/// Parses `liteforge://guide?pack=<slug>&flavor=<flavor>` guide-pack install deep-links.
pub fn parse_guide_deeplink(raw: &str) -> Option<DeepLinkGuidePack> {
    let trimmed = raw.trim();
    let parsed = Url::parse(trimmed).ok()?;
    if !parsed.scheme().eq_ignore_ascii_case("liteforge") {
        return None;
    }
    let host = parsed.host_str().unwrap_or("");
    if !host.eq_ignore_ascii_case("guide") && !host.eq_ignore_ascii_case("guide-pack") {
        return None;
    }
    let mut pack: Option<String> = None;
    let mut flavor: Option<String> = None;
    for (k, v) in parsed.query_pairs() {
        let val = v.trim();
        if val.is_empty() {
            continue;
        }
        match k.to_ascii_lowercase().as_str() {
            "pack" | "slug" | "id" => pack = Some(val.to_string()),
            "flavor" => flavor = Some(val.to_string()),
            _ => {}
        }
    }
    pack.map(|p| DeepLinkGuidePack { pack: p, flavor })
}

/// Parses `liteforge://auth/callback?code=...&state=...` OAuth callback deep-links.
pub fn parse_auth_deeplink(raw: &str) -> Option<DeepLinkAuthCallback> {
    let trimmed = raw.trim();
    let parsed = Url::parse(trimmed).ok()?;
    if !parsed.scheme().eq_ignore_ascii_case("liteforge") {
        return None;
    }
    let host = parsed.host_str().unwrap_or("");
    let path = parsed.path();
    let is_auth = host.eq_ignore_ascii_case("auth")
        || host.eq_ignore_ascii_case("callback")
        || path.to_ascii_lowercase().contains("callback");
    if !is_auth {
        return None;
    }

    let mut code = None;
    let mut state = None;
    let mut error = None;
    for (k, v) in parsed.query_pairs() {
        let val = v.trim();
        if val.is_empty() {
            continue;
        }
        match k.to_ascii_lowercase().as_str() {
            "code" => code = Some(val.to_string()),
            "state" => state = Some(val.to_string()),
            "error" | "error_description" => error = Some(val.to_string()),
            _ => {}
        }
    }
    if code.is_none() && error.is_none() {
        return None;
    }
    Some(DeepLinkAuthCallback { code, state, error })
}

/// Parses `curseforge://` and `liteforge://` addon install deeplink URLs:
/// - `curseforge://install?addonId=61284`
/// - `curseforge://install?addonId=61284&fileId=5678901`
/// - `curseforge://install?modId=61284`
/// - `curseforge://addon/61284`
/// - `liteforge://install?addonId=61284`
pub fn parse_deeplink(raw: &str) -> Option<DeepLinkInstall> {
    let trimmed = raw.trim();
    let parsed = Url::parse(trimmed).ok()?;
    let scheme = parsed.scheme().to_ascii_lowercase();
    if scheme != "curseforge" && scheme != "liteforge" {
        return None;
    }
    if scheme == "liteforge"
        && (parse_auth_deeplink(trimmed).is_some() || parse_guide_deeplink(trimmed).is_some())
    {
        return None;
    }

    let mut addon_id: Option<String> = None;
    let mut file_id: Option<String> = None;

    for (k, v) in parsed.query_pairs() {
        let key = k.to_ascii_lowercase();
        let val = v.trim();
        if val.is_empty() {
            continue;
        }
        match key.as_str() {
            "addonid" | "modid" | "projectid" | "id" => {
                if val.chars().all(|c| c.is_ascii_digit()) {
                    addon_id = Some(val.to_string());
                }
            }
            "fileid" => {
                if val.chars().all(|c| c.is_ascii_digit()) {
                    file_id = Some(val.to_string());
                }
            }
            _ => {}
        }
    }

    // Fallback: path-based URL like `curseforge://addon/61284` or `curseforge://install/61284/56789`
    if addon_id.is_none() {
        let numeric_segments: Vec<&str> = parsed
            .path_segments()
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
            .collect();
        if let Some(first) = numeric_segments.first() {
            addon_id = Some((*first).to_string());
            if file_id.is_none() {
                if let Some(second) = numeric_segments.get(1) {
                    file_id = Some((*second).to_string());
                }
            }
        }
    }

    addon_id.map(|id| DeepLinkInstall {
        addon_id: id,
        file_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_curseforge_install_and_liteforge_auth_deeplinks() {
        assert_eq!(
            parse_deeplink("curseforge://install?addonId=61284&fileId=5678901"),
            Some(DeepLinkInstall {
                addon_id: "61284".to_string(),
                file_id: Some("5678901".to_string()),
            })
        );
        assert_eq!(
            parse_deeplink("curseforge://install?addonId=61284"),
            Some(DeepLinkInstall {
                addon_id: "61284".to_string(),
                file_id: None,
            })
        );
        assert_eq!(
            parse_deeplink("curseforge://addon/61284"),
            Some(DeepLinkInstall {
                addon_id: "61284".to_string(),
                file_id: None,
            })
        );
        assert_eq!(
            parse_auth_deeplink("liteforge://auth/callback?code=lfc_123abc&state=st999"),
            Some(DeepLinkAuthCallback {
                code: Some("lfc_123abc".to_string()),
                state: Some("st999".to_string()),
                error: None,
            })
        );
        assert_eq!(
            parse_deeplink("liteforge://auth/callback?code=lfc_123abc"),
            None
        );
        assert_eq!(
            parse_guide_deeplink("liteforge://guide?pack=forever-1-60-official&flavor=forever"),
            Some(DeepLinkGuidePack {
                pack: "forever-1-60-official".to_string(),
                flavor: Some("forever".to_string()),
            })
        );
        assert_eq!(
            parse_deeplink("liteforge://guide?pack=forever-1-60-official&flavor=forever"),
            None
        );
        assert_eq!(parse_deeplink("https://example.com/foo"), None);
    }
}
