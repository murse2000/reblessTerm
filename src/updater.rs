//! GitHub 릴리스 기반 자동 업데이트 (검사/다운로드/교체)

use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// 업데이트를 조회할 GitHub 저장소 (owner/repo)
pub const GITHUB_REPO: &str = "murse2000/reblessTerm";

/// 현재 앱 버전
pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// GitHub 최신 릴리스 정보
#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub tag: String,
    pub name: String,
    pub body: String,
    pub asset_url: String,
}

/// 후보 버전이 현재 버전보다 최신이면 true ('v' 접두사와 프리릴리스 접미사는 무시)
pub fn is_newer(current: &str, candidate: &str) -> bool {
    version_parts(candidate) > version_parts(current)
}

fn version_parts(version: &str) -> Vec<u64> {
    let trimmed = version.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split('-').next().unwrap_or(trimmed);
    core.split('.')
        .map(|part| part.parse::<u64>().unwrap_or(0))
        .collect()
}

/// GitHub 릴리스 API 응답에서 앱 실행 파일 에셋을 찾는다.
pub fn parse_latest_release(json: &serde_json::Value) -> Option<ReleaseInfo> {
    let tag = json.get("tag_name")?.as_str()?.to_string();
    let name = json
        .get("name")
        .and_then(|value| value.as_str())
        .unwrap_or(&tag)
        .to_string();
    let body = json
        .get("body")
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .to_string();
    let assets = json.get("assets")?.as_array()?;
    let asset = assets.iter().find(|item| {
        item.get("name")
            .and_then(|value| value.as_str())
            .map(|name| name == "reblessTerm.exe" || name.ends_with(".exe"))
            .unwrap_or(false)
    })?;
    Some(ReleaseInfo {
        tag,
        name,
        body,
        asset_url: asset.get("browser_download_url")?.as_str()?.to_string(),
    })
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout(Duration::from_secs(120))
        .build()
}

/// 최신 릴리스를 조회하고, 새 버전이 있으면 정보를 반환한다.
pub fn check_latest() -> Result<Option<ReleaseInfo>, String> {
    let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
    let response = agent()
        .get(&url)
        .set("User-Agent", "reblessTerm-Updater")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("릴리스 조회 실패: {e}"))?;
    let text = response
        .into_string()
        .map_err(|e| format!("릴리스 응답 읽기 실패: {e}"))?;
    let json: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("릴리스 응답 파싱 실패: {e}"))?;
    match parse_latest_release(&json) {
        Some(info) if is_newer(current_version(), &info.tag) => Ok(Some(info)),
        _ => Ok(None),
    }
}

/// 에셋 URL에서 실행 파일을 다운로드해 dest에 저장한다.
pub fn download_asset(url: &str, dest: &Path) -> Result<(), String> {
    let response = agent()
        .get(url)
        .set("User-Agent", "reblessTerm-Updater")
        .call()
        .map_err(|e| format!("다운로드 실패: {e}"))?;
    let mut reader = response.into_reader();
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|e| format!("다운로드 데이터 읽기 실패: {e}"))?;
    if bytes.is_empty() {
        return Err("다운로드한 파일이 비어 있습니다.".to_string());
    }
    fs::write(dest, bytes).map_err(|e| format!("다운로드 파일 저장 실패: {e}"))
}

/// 다운로드 경로 (실행 파일명 + ".download", 같은 폴더라 교체가 원자적이다)
pub fn download_target_path(current: &Path) -> PathBuf {
    with_suffix(current, ".download")
}

/// 교체 전 백업 경로 (실행 파일명 + ".old")
fn backup_path(current: &Path) -> PathBuf {
    with_suffix(current, ".old")
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_else(|| "reblessTerm.exe".to_string());
    name.push_str(suffix);
    path.with_file_name(name)
}

/// 다운로드한 실행 파일로 현재 실행 파일을 교체한다. 교체된 경로를 반환한다.
pub fn replace_executable(current: &Path, downloaded: &Path) -> Result<PathBuf, String> {
    #[cfg(windows)]
    {
        // Windows는 실행 중인 exe를 덮어쓸 수 없어 백업으로 이름만 바꾼다.
        let old_path = backup_path(current);
        let _ = fs::remove_file(&old_path);
        fs::rename(current, &old_path)
            .map_err(|e| format!("현재 실행 파일 백업 실패: {e}"))?;
        if let Err(e) = fs::rename(downloaded, current) {
            let _ = fs::rename(&old_path, current);
            return Err(format!("실행 파일 교체 실패: {e}"));
        }
        Ok(current.to_path_buf())
    }
    #[cfg(not(windows))]
    {
        fs::rename(downloaded, current)
            .map_err(|e| format!("실행 파일 교체 실패: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(current, fs::Permissions::from_mode(0o755));
        }
        Ok(current.to_path_buf())
    }
}

/// 이전 업데이트의 잔여 파일(백업/부분 다운로드)을 정리한다.
pub fn cleanup_stale_files(current: &Path) {
    let _ = fs::remove_file(backup_path(current));
    let _ = fs::remove_file(download_target_path(current));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare() {
        assert!(is_newer("1.0.0", "v1.0.1"));
        assert!(is_newer("1.2.0", "v1.10.0"));
        assert!(is_newer("0.9.9", "v1.0.0"));
        assert!(!is_newer("1.0.0", "v1.0.0"));
        assert!(!is_newer("2.0.0", "v1.9.9"));
        assert!(!is_newer("1.0.0", "v1.0.0-beta"));
        assert!(!is_newer("1.0.0", "1.0.0"));
    }

    #[test]
    fn parse_release_picks_exe_asset() {
        let json = serde_json::json!({
            "tag_name": "v1.2.3",
            "name": "reblessTerm v1.2.3",
            "body": "릴리스 노트",
            "assets": [
                { "name": "checksums.txt", "browser_download_url": "https://example.com/sums" },
                { "name": "reblessTerm.exe", "browser_download_url": "https://example.com/app.exe" }
            ]
        });
        let info = parse_latest_release(&json).expect("릴리스를 파싱해야 합니다");
        assert_eq!(info.tag, "v1.2.3");
        assert_eq!(info.body, "릴리스 노트");
        assert_eq!(info.asset_url, "https://example.com/app.exe");
    }

    #[test]
    fn parse_release_without_exe_asset_is_none() {
        let json = serde_json::json!({
            "tag_name": "v1.2.3",
            "name": "reblessTerm v1.2.3",
            "body": "",
            "assets": [
                { "name": "notes.txt", "browser_download_url": "https://example.com/notes" }
            ]
        });
        assert!(parse_latest_release(&json).is_none());
    }

    #[test]
    fn replace_executable_swaps_content() {
        let unique = format!(
            "reblessTerm-updater-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let dir = std::env::temp_dir().join(unique);
        fs::create_dir_all(&dir).unwrap();
        let current = dir.join("reblessTerm.exe");
        let downloaded = dir.join("downloaded.exe");
        fs::write(&current, b"old-binary").unwrap();
        fs::write(&downloaded, b"new-binary").unwrap();

        let replaced = replace_executable(&current, &downloaded).unwrap();
        assert_eq!(replaced, current);
        assert_eq!(fs::read(&current).unwrap(), b"new-binary");

        let _ = fs::remove_dir_all(&dir);
    }
}
