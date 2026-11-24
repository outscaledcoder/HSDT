//! Updating the tracker from GitHub Releases: the latest release of the repository set
//! in Settings ("owner/name") is compared with this version; if it's newer, its .exe
//! is downloaded next to this one and swapped in (Windows lets a running program be
//! renamed, so this one steps aside as `.old` and is deleted at the next start), and
//! the new one is started.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// A release newer than this version, ready to install.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: String,
    /// The .exe to download.
    pub download: String,
    /// The release's notes, as written on GitHub.
    pub notes: String,
}

/// What the updater is doing, for the window to show.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum State {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Installing,
    Failed(String),
}

static STATE: Mutex<State> = Mutex::new(State::Idle);

pub fn state() -> State {
    STATE.lock().unwrap().clone()
}

fn set(state: State) {
    *STATE.lock().unwrap() = state;
}

/// Looks for a newer release of `repo` in the background.
pub fn check(repo: &str, repaint: impl Fn() + Send + 'static) {
    let repo = repo.trim().to_string();
    if repo.is_empty() || matches!(state(), State::Checking | State::Installing) {
        return;
    }
    set(State::Checking);
    std::thread::spawn(move || {
        set(match latest(&repo) {
            Ok(Some(release)) => State::Available(release),
            Ok(None) => State::UpToDate,
            Err(e) => State::Failed(e),
        });
        repaint();
    });
}

/// Downloads `release`, swaps it in for this program and starts it; the caller then
/// closes this one.
pub fn install(release: &Release) -> Result<(), String> {
    set(State::Installing);
    let result = (|| -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let bytes = crate::cards::http_get(&release.download)?;
        if !bytes.starts_with(b"MZ") {
            return Err("the download isn't a Windows program".into());
        }
        swap_in(&exe, &bytes)?;
        std::process::Command::new(&exe).spawn().map_err(|e| format!("couldn't start the new version: {e}"))?;
        Ok(())
    })();
    if let Err(e) = &result {
        set(State::Failed(e.clone()));
    }
    result
}

/// Puts `bytes` in place of the program at `exe`, keeping the old one as `.old`.
fn swap_in(exe: &Path, bytes: &[u8]) -> Result<(), String> {
    let new = exe.with_extension("exe.new");
    let old = old_copy(exe);
    std::fs::write(&new, bytes).map_err(|e| format!("couldn't save the download: {e}"))?;
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old).map_err(|e| format!("couldn't move this version aside: {e}"))?;
    if let Err(e) = std::fs::rename(&new, exe) {
        let _ = std::fs::rename(&old, exe);
        return Err(format!("couldn't put the new version in place: {e}"));
    }
    Ok(())
}

fn old_copy(exe: &Path) -> PathBuf {
    exe.with_extension("exe.old")
}

/// Deletes the version an update replaced, once it's no longer running.
pub fn clean_up() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(old_copy(&exe));
    }
}

/// The latest release of `repo`, if it's newer than this version.
fn latest(repo: &str) -> Result<Option<Release>, String> {
    if !repo.split('/').all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))) || repo.matches('/').count() != 1 {
        return Err("the repository should look like owner/name".into());
    }
    let body = crate::cards::http_get(&format!("https://api.github.com/repos/{repo}/releases/latest"))?;
    let release = parse_release(&body)?;
    Ok(release.filter(|r| newer(&r.version, env!("CARGO_PKG_VERSION"))))
}

/// The version, .exe and notes of a GitHub release (the API's JSON).
fn parse_release(body: &[u8]) -> Result<Option<Release>, String> {
    let json: serde_json::Value = serde_json::from_slice(body).map_err(|e| format!("unexpected answer from GitHub: {e}"))?;
    let Some(tag) = json["tag_name"].as_str() else {
        return Err(json["message"].as_str().unwrap_or("no release found").to_string());
    };
    let download = json["assets"].as_array().into_iter().flatten().find_map(|a| {
        let name = a["name"].as_str()?;
        name.to_ascii_lowercase().ends_with(".exe").then(|| a["browser_download_url"].as_str().map(str::to_string))?
    });
    Ok(download.map(|download| Release {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        download,
        notes: json["body"].as_str().unwrap_or_default().to_string(),
    }))
}

/// Whether version `a` ("1.2.3") is newer than `b`.
fn newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> { v.split(['.', '-', '+']).map_while(|p| p.parse().ok()).collect() };
    parts(a) > parts(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(newer("0.2.0", "0.1.9"));
        assert!(newer("1.0.0", "0.9.12"));
        assert!(newer("0.1.10", "0.1.9"), "numbers, not text");
        assert!(!newer("0.1.0", "0.1.0"));
        assert!(!newer("0.1.0", "0.2.0"));
    }

    #[test]
    fn reads_a_github_release() {
        let body = br#"{"tag_name":"v0.3.1","body":"Fixes","assets":[
            {"name":"notes.txt","browser_download_url":"https://x/notes.txt"},
            {"name":"hs-tracker.exe","browser_download_url":"https://x/hs-tracker.exe"}]}"#;
        assert_eq!(
            parse_release(body).unwrap(),
            Some(Release { version: "0.3.1".into(), download: "https://x/hs-tracker.exe".into(), notes: "Fixes".into() })
        );
        // A release without a program to download isn't one to install.
        assert_eq!(parse_release(br#"{"tag_name":"v9.0.0","assets":[]}"#).unwrap(), None);
        // GitHub's answer when there's no release.
        assert_eq!(parse_release(br#"{"message":"Not Found"}"#).unwrap_err(), "Not Found");
    }

    #[test]
    fn swaps_the_new_version_in() {
        let dir = std::env::temp_dir().join(format!("hs-tracker-update-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("hs-tracker.exe");
        std::fs::write(&exe, b"MZ old").unwrap();
        swap_in(&exe, b"MZ new").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ new");
        assert_eq!(std::fs::read(old_copy(&exe)).unwrap(), b"MZ old");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
