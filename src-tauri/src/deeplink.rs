use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeepLinkInstall {
    pub addon_id: String,
    pub file_id: Option<String>,
}

/// Parses `curseforge://` and `liteforge://` deeplink URLs:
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
    fn parses_curseforge_install_deeplinks() {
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
        assert_eq!(parse_deeplink("https://example.com/foo"), None);
    }
}
