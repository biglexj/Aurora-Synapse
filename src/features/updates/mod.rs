//! Verificación de actualizaciones en GitHub Releases y saneado de notas.

use serde::{Deserialize, Serialize};

pub const APP_CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
    pub size: u64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct UpdateCheckResult {
    pub available: bool,
    pub is_ahead: bool,
    pub current_version: String,
    pub latest_version: String,
    pub release_name: String,
    pub release_notes: String,
    pub published_at: String,
    pub html_url: String,
    pub exe_url: Option<String>,
    pub apk_url: Option<String>,
    pub assets: Vec<ReleaseAsset>,
}

pub fn is_version_greater(remote: &str, current: &str) -> bool {
    let parse_parts = |s: &str| -> Vec<u32> {
        s.split('.')
            .map(|p| {
                p.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
            })
            .filter_map(|p| p.parse::<u32>().ok())
            .collect()
    };

    let r_parts = parse_parts(remote);
    let c_parts = parse_parts(current);
    let max_len = r_parts.len().max(c_parts.len());

    for i in 0..max_len {
        let r = r_parts.get(i).copied().unwrap_or(0);
        let c = c_parts.get(i).copied().unwrap_or(0);
        if r > c {
            return true;
        }
        if r < c {
            return false;
        }
    }
    false
}

pub fn sanitize_release_notes(body: &str) -> String {
    if body.trim().is_empty() {
        return "Mejoras de estabilidad, rendimiento y enrutamiento en Synapse.".to_string();
    }
    let mut out = Vec::new();
    for raw_line in body.lines() {
        let mut line = raw_line.trim().to_string();
        if line.starts_with('#') {
            line = line.trim_start_matches('#').trim().to_string();
        } else if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            line = format!("• {}", rest.trim());
        }
        line = strip_markdown_links(&line);
        line = line.replace(['*', '_', '~', '`'], "");
        out.push(line);
    }
    out.join("\n").trim().to_string()
}

fn strip_markdown_links(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(open) = rest.find('[') {
        result.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        if let Some(close) = after_open.find("](") {
            let text = &after_open[..close];
            let after_mid = &after_open[close + 2..];
            if let Some(end_paren) = after_mid.find(')') {
                result.push_str(text);
                rest = &after_mid[end_paren + 1..];
                continue;
            }
        }
        result.push('[');
        rest = after_open;
    }
    result.push_str(rest);
    result
}

pub async fn check_for_updates() -> Result<UpdateCheckResult, String> {
    let client = reqwest::Client::builder()
        .user_agent(format!("Synapse/{APP_CURRENT_VERSION}"))
        .build()
        .map_err(|e| e.to_string())?;

    let url = "https://api.github.com/repos/biglexj/Aurora-Synapse/releases/latest";
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Error conectando con GitHub: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub API retornó status: {}", resp.status()));
    }

    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Error parseando respuesta JSON: {e}"))?;

    let tag_name = json["tag_name"].as_str().unwrap_or("").to_string();
    let release_name = json["name"].as_str().unwrap_or(&tag_name).to_string();
    let body = json["body"].as_str().unwrap_or("").to_string();
    let published_at = json["published_at"].as_str().unwrap_or("").to_string();
    let html_url = json["html_url"]
        .as_str()
        .unwrap_or("https://github.com/biglexj/Aurora-Synapse/releases")
        .to_string();

    let clean_tag = tag_name.trim_start_matches('v');
    let mut assets = Vec::new();
    let mut exe_url = None;
    let mut apk_url = None;

    if let Some(asset_arr) = json["assets"].as_array() {
        for a in asset_arr {
            let name = a["name"].as_str().unwrap_or("").to_string();
            let dl_url = a["browser_download_url"].as_str().unwrap_or("").to_string();
            let size = a["size"].as_u64().unwrap_or(0);

            if name.ends_with(".exe") && !name.contains("-portable") {
                exe_url = Some(dl_url.clone());
            }
            if name.ends_with(".apk") {
                apk_url = Some(dl_url.clone());
            }

            assets.push(ReleaseAsset {
                name,
                browser_download_url: dl_url,
                size,
            });
        }
    }

    let available = is_version_greater(clean_tag, APP_CURRENT_VERSION);
    let is_ahead = !clean_tag.is_empty() && is_version_greater(APP_CURRENT_VERSION, clean_tag);

    Ok(UpdateCheckResult {
        available,
        is_ahead,
        current_version: APP_CURRENT_VERSION.to_string(),
        latest_version: if clean_tag.is_empty() {
            APP_CURRENT_VERSION.to_string()
        } else {
            clean_tag.to_string()
        },
        release_name,
        release_notes: body,
        published_at,
        html_url,
        exe_url,
        apk_url,
        assets,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_tags() {
        assert!(is_version_greater("1.0.2", "1.0.1"));
        assert!(is_version_greater("2.0.0", "1.9.9"));
        assert!(!is_version_greater("1.0.1", "1.0.1"));
        assert!(!is_version_greater("1.0.0", "1.0.1"));
    }

    #[test]
    fn sanitizes_markdown_notes() {
        let out = sanitize_release_notes("## Novedades\n- [Enlace](https://example.com) con *texto*");
        assert_eq!(out, "Novedades\n• Enlace con texto");
    }
}
