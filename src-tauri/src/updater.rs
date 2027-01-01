use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use tauri::{AppHandle, Emitter};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const RELEASES_API_URL: &str =
    "https://api.github.com/repos/japanesepianoman/aquagemini-windows/releases?per_page=15";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub version: String,
    pub name: String,
    pub body: String,
    pub published_at: String,
    pub html_url: String,
    pub installer_url: Option<String>,
    pub installer_name: Option<String>,
    pub installer_size: Option<u64>,
    pub is_newer: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub has_update: bool,
    pub latest: Option<ReleaseInfo>,
    pub releases: Vec<ReleaseInfo>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub downloaded: u64,
    pub total: Option<u64>,
    pub percent: Option<u8>,
    pub status: String,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    size: u64,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    published_at: Option<String>,
    html_url: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<GitHubAsset>,
}

pub fn normalize_version(tag: &str) -> &str {
    tag.trim().trim_start_matches(['v', 'V'])
}

fn parse_semver_tuple(v: &str) -> Option<(u64, u64, u64)> {
    let cleaned = normalize_version(v).split('-').next()?.trim();
    let mut parts = cleaned.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

/// Returns true if `remote` is strictly newer than `current`.
pub fn is_version_newer(remote: &str, current: &str) -> bool {
    match (parse_semver_tuple(remote), parse_semver_tuple(current)) {
        (Some(r), Some(c)) => r > c,
        _ => normalize_version(remote) != normalize_version(current),
    }
}

fn pick_windows_installer(assets: &[GitHubAsset]) -> Option<&GitHubAsset> {
    // Prefer NSIS x64 setup.exe, fallback to MSI.
    assets
        .iter()
        .find(|a| {
            let lower = a.name.to_ascii_lowercase();
            lower.ends_with("-setup.exe") || (lower.ends_with(".exe") && lower.contains("setup"))
        })
        .or_else(|| assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".msi")))
}

pub async fn check_for_updates(client: &reqwest::Client) -> Result<UpdateCheckResult, String> {
    let response = client
        .get(RELEASES_API_URL)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", format!("AquaGemini-Windows/{CURRENT_VERSION}"))
        .send()
        .await
        .map_err(|e| format!("更新確認の通信に失敗しました: {e}"))?;

    if !response.status().is_success() {
        let code = response.status().as_u16();
        if code == 403 || code == 429 {
            return check_latest_via_web_redirect(client).await;
        }
        return Err(format!("GitHub Releases の取得に失敗しました (HTTP {code})"));
    }

    let raw_releases: Vec<GitHubRelease> = response
        .json()
        .await
        .map_err(|e| format!("更新情報の解析に失敗しました: {e}"))?;

    let mut releases: Vec<ReleaseInfo> = raw_releases
        .into_iter()
        .filter(|r| !r.draft && !r.prerelease)
        .map(|r| {
            let version = normalize_version(&r.tag_name).to_string();
            let newer = is_version_newer(&version, CURRENT_VERSION);
            let installer = pick_windows_installer(&r.assets);
            ReleaseInfo {
                tag_name: r.tag_name.clone(),
                version,
                name: r
                    .name
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| r.tag_name.clone()),
                body: r.body.unwrap_or_default(),
                published_at: r.published_at.unwrap_or_default(),
                html_url: r.html_url,
                installer_url: installer.map(|a| a.browser_download_url.clone()),
                installer_name: installer.map(|a| a.name.clone()),
                installer_size: installer.map(|a| a.size),
                is_newer: newer,
            }
        })
        .collect();

    // Sort newest version first when parseable.
    releases.sort_by(|a, b| {
        match (parse_semver_tuple(&b.version), parse_semver_tuple(&a.version)) {
            (Some(bv), Some(av)) => bv.cmp(&av),
            _ => b.published_at.cmp(&a.published_at),
        }
    });

    let latest = releases.first().cloned();
    let has_update = latest
        .as_ref()
        .map(|r| r.is_newer && r.installer_url.is_some())
        .unwrap_or(false);

    Ok(UpdateCheckResult {
        current_version: CURRENT_VERSION.to_string(),
        latest_version: latest.as_ref().map(|r| r.version.clone()),
        has_update,
        latest,
        releases,
    })
}

/// Fallback when unauthenticated GitHub REST API hits HTTP 403/429 rate limit.
/// Resolves `github.com/.../releases/latest` (not subject to REST API rate limits).
async fn check_latest_via_web_redirect(
    client: &reqwest::Client,
) -> Result<UpdateCheckResult, String> {
    let latest_url = "https://github.com/japanesepianoman/aquagemini-windows/releases/latest";
    let resp = client
        .get(latest_url)
        .header("User-Agent", format!("AquaGemini-Windows/{CURRENT_VERSION}"))
        .send()
        .await
        .map_err(|e| format!("更新確認に失敗しました (フォールバック通信エラー): {e}"))?;

    let final_url = resp.url().as_str().to_string();
    let tag = final_url
        .split("/releases/tag/")
        .nth(1)
        .map(|s| s.trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            "GitHub API のレート制限 (HTTP 403) に達しました。しばらく待ってから再試行してください。"
                .to_string()
        })?;

    let version = normalize_version(&tag).to_string();
    let newer = is_version_newer(&version, CURRENT_VERSION);
    let installer_name = format!("AquaGemini_{version}_x64-setup.exe");
    let installer_url = format!(
        "https://github.com/japanesepianoman/aquagemini-windows/releases/download/{tag}/{installer_name}"
    );

    let info = ReleaseInfo {
        tag_name: tag.clone(),
        version: version.clone(),
        name: format!("AquaGemini Windows {tag}"),
        body: "GitHub API レート制限のため簡易モードで取得しました。詳細は Releases ページをご確認ください。".to_string(),
        published_at: String::new(),
        html_url: final_url,
        installer_url: Some(installer_url),
        installer_name: Some(installer_name),
        installer_size: None,
        is_newer: newer,
    };

    Ok(UpdateCheckResult {
        current_version: CURRENT_VERSION.to_string(),
        latest_version: Some(version),
        has_update: newer,
        latest: Some(info.clone()),
        releases: vec![info],
    })
}

pub async fn download_and_install_update(
    app: &AppHandle,
    client: &reqwest::Client,
    url: String,
    file_name: String,
) -> Result<(), String> {
    if !url.starts_with("https://github.com/")
        && !url.starts_with("https://objects.githubusercontent.com/")
    {
        return Err("許可されていないダウンロード元 URL です。".to_string());
    }

    let safe_name = file_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .collect::<String>();
    if safe_name.is_empty() {
        return Err("インストーラーファイル名が不正です。".to_string());
    }

    let update_dir = std::env::temp_dir().join("AquaGeminiUpdate");
    fs::create_dir_all(&update_dir)
        .map_err(|e| format!("一時フォルダの作成に失敗しました: {e}"))?;
    let target_path = update_dir.join(&safe_name);

    let _ = app.emit(
        "aquagemini://update-progress",
        UpdateProgress {
            downloaded: 0,
            total: None,
            percent: Some(0),
            status: "ダウンロードを開始しています…".to_string(),
        },
    );

    let mut response = client
        .get(&url)
        .header("User-Agent", format!("AquaGemini-Windows/{CURRENT_VERSION}"))
        .send()
        .await
        .map_err(|e| format!("インストーラーのダウンロードに失敗しました: {e}"))?;

    if !response.status().is_success() {
        let code = response.status().as_u16();
        return Err(format!("ダウンロードに失敗しました (HTTP {code})"));
    }

    let total = response.content_length();
    let mut file = fs::File::create(&target_path)
        .map_err(|e| format!("インストーラーの保存先作成に失敗しました: {e}"))?;

    let mut downloaded: u64 = 0;
    let mut last_percent: Option<u8> = None;

    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| format!("ダウンロード中に通信エラーが発生しました: {e}"))?
    {
        file.write_all(&chunk)
            .map_err(|e| format!("インストーラーの書き込みに失敗しました: {e}"))?;
        downloaded += chunk.len() as u64;

        let percent = total.map(|t| {
            if t == 0 {
                100
            } else {
                ((downloaded as f64 / t as f64) * 100.0).min(100.0) as u8
            }
        });

        if percent != last_percent || total.is_none() {
            last_percent = percent;
            let _ = app.emit(
                "aquagemini://update-progress",
                UpdateProgress {
                    downloaded,
                    total,
                    percent,
                    status: "ダウンロード中…".to_string(),
                },
            );
        }
    }

    file.flush()
        .map_err(|e| format!("ファイルのフラッシュに失敗しました: {e}"))?;
    drop(file);

    let _ = app.emit(
        "aquagemini://update-progress",
        UpdateProgress {
            downloaded,
            total: Some(downloaded),
            percent: Some(100),
            status: "インストーラーを起動しています…".to_string(),
        },
    );

    #[cfg(windows)]
    {
        let mut cmd = if safe_name.to_ascii_lowercase().ends_with(".msi") {
            let mut c = std::process::Command::new("msiexec");
            c.arg("/i").arg(&target_path);
            c
        } else {
            std::process::Command::new(&target_path)
        };
        cmd.spawn()
            .map_err(|e| format!("インストーラーの起動に失敗しました: {e}"))?;

        let app_exit = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(700)).await;
            app_exit.exit(0);
        });
        Ok(())
    }

    #[cfg(not(windows))]
    {
        Err(format!(
            "インストーラーを保存しました（Windows 以外のため自動起動はスキップ）: {}",
            target_path.display()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_works() {
        assert!(is_version_newer("0.1.2", "0.1.1"));
        assert!(is_version_newer("v0.2.0", "0.1.9"));
        assert!(is_version_newer("1.0.0", "0.9.9"));
        assert!(!is_version_newer("0.1.1", "0.1.1"));
        assert!(!is_version_newer("v0.1.0", "0.1.1"));
    }

    #[test]
    fn picks_nsis_setup_exe_over_msi() {
        let assets = vec![
            GitHubAsset {
                name: "AquaGemini_0.1.2_x64_en-US.msi".into(),
                size: 1000,
                browser_download_url: "https://github.com/a/b.msi".into(),
            },
            GitHubAsset {
                name: "AquaGemini_0.1.2_x64-setup.exe".into(),
                size: 900,
                browser_download_url: "https://github.com/a/b-setup.exe".into(),
            },
        ];
        let picked = pick_windows_installer(&assets).unwrap();
        assert_eq!(picked.name, "AquaGemini_0.1.2_x64-setup.exe");
    }
}
