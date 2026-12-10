//! Update checker JSON parsing and tag check (`UpdateChecker.kt`).

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const DEFAULT_REPO: &str = "FluXolo/AA-Bridge";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub version: String,
    pub title: String,
    pub html_url: String,
    pub apk_url: Option<String>,
}

pub fn parse_latest_release_json(
    body: &str,
    current_version: &str,
) -> Result<Option<ReleaseInfo>, String> {
    let val: Value = serde_json::from_str(body).map_err(|e| format!("invalid JSON: {e}"))?;
    let tag_raw = val
        .get("tag_name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "missing tag_name".to_string())?;
    let version = tag_raw.strip_prefix('v').unwrap_or(tag_raw).to_string();
    if !is_update_available(&version, current_version) {
        return Ok(None);
    }
    let html_url = val
        .get("html_url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "missing html_url".to_string())?
        .to_string();
    let apk_url = val
        .get("assets")
        .and_then(|v| v.as_array())
        .and_then(|assets| {
            assets.iter().find_map(|asset| {
                let name = asset.get("name").and_then(|v| v.as_str())?;
                if name.ends_with(".apk") {
                    asset
                        .get("browser_download_url")
                        .and_then(|v| v.as_str())
                        .map(str::to_string)
                } else {
                    None
                }
            })
        });
    Ok(Some(ReleaseInfo {
        tag_name: tag_raw.to_string(),
        title: format!("Update available: v{version}"),
        version,
        html_url,
        apk_url,
    }))
}

pub fn is_update_available(latest_tag_without_v: &str, current_version: &str) -> bool {
    latest_tag_without_v != current_version
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_newer_release_and_picks_apk_asset() {
        let body = r#"{
            "tag_name": "v1.4.0",
            "html_url": "https://github.com/FluXolo/AA-Bridge/releases/tag/v1.4.0",
            "assets": [
                {"name": "notes.txt", "browser_download_url": "https://example.com/notes.txt"},
                {"name": "AA-Bridge-v1.4.0.apk", "browser_download_url": "https://example.com/app.apk"}
            ]
        }"#;
        let info = parse_latest_release_json(body, "1.3.1").unwrap().unwrap();
        assert_eq!("Update available: v1.4.0", info.title);
        assert_eq!(
            Some("https://example.com/app.apk".to_string()),
            info.apk_url
        );
        assert!(parse_latest_release_json(body, "1.4.0").unwrap().is_none());
    }
}
