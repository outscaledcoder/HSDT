//! Finding and following Hearthstone's log files.
//!
//! Hearthstone writes logs to `<install>\Logs\Hearthstone_YYYY_MM_DD_HH_MM_SS\`,
//! a new folder per launch. Which logs it writes is controlled by
//! `%LOCALAPPDATA%\Blizzard\Hearthstone\log.config`.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// `<install>\Logs`, or `None` if Hearthstone can't be found.
pub fn find_logs_root(install_override: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    candidates.extend(install_override.map(Path::to_path_buf));
    candidates.extend(std::env::var_os("HEARTHSTONE_DIR").map(PathBuf::from));
    candidates.extend(install_dir_from_registry());
    for drive in ["C", "D", "E", "F"] {
        candidates.push(format!(r"{drive}:\Program Files (x86)\Hearthstone").into());
        candidates.push(format!(r"{drive}:\Program Files\Hearthstone").into());
        candidates.push(format!(r"{drive}:\Games\Hearthstone").into());
        candidates.push(format!(r"{drive}:\Hearthstone").into());
    }
    candidates.push("/Applications/Hearthstone".into());

    candidates.into_iter().find_map(|dir| {
        // Accept either the install folder or the Logs folder itself.
        if dir.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Logs")) && dir.is_dir() {
            return Some(dir);
        }
        let logs = dir.join("Logs");
        logs.is_dir().then_some(logs)
    })
}

/// The folder the running (or most recent) Hearthstone session writes to.
/// Session folder names sort chronologically. Older clients wrote straight into `Logs`.
pub fn current_log_dir(root: &Path) -> PathBuf {
    std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("Hearthstone_"))
        .max()
        .map(|name| root.join(name))
        .unwrap_or_else(|| root.to_path_buf())
}

#[cfg(windows)]
fn install_dir_from_registry() -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new("reg")
        .args([
            "query",
            r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Hearthstone",
            "/v",
            "InstallLocation",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().find(|l| l.contains("InstallLocation"))?;
    let path = line.split("REG_SZ").nth(1)?.trim();
    (!path.is_empty()).then(|| PathBuf::from(path))
}

#[cfg(not(windows))]
fn install_dir_from_registry() -> Option<PathBuf> {
    None
}

/// Follows a log file like `tail -f`, surviving truncation and rotation.
pub struct Tail {
    path: PathBuf,
    pos: u64,
    partial: Vec<u8>,
}

impl Tail {
    pub fn new(path: PathBuf) -> Self {
        Tail { path, pos: 0, partial: Vec::new() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Complete lines appended since the last call. The file is opened per call
    /// (Rust opens with full sharing on Windows), so Hearthstone can rotate it freely.
    pub fn poll(&mut self) -> Vec<String> {
        let Ok(mut file) = File::open(&self.path) else {
            return Vec::new();
        };
        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
        if len < self.pos {
            // Truncated or replaced by a fresh file: start over.
            self.pos = 0;
            self.partial.clear();
        }
        if len == self.pos || file.seek(SeekFrom::Start(self.pos)).is_err() {
            return Vec::new();
        }
        let mut buf = Vec::new();
        if file.take(len - self.pos).read_to_end(&mut buf).is_err() {
            return Vec::new();
        }
        self.pos += buf.len() as u64;
        self.partial.extend_from_slice(&buf);

        let mut lines = Vec::new();
        let mut start = 0;
        while let Some(i) = self.partial[start..].iter().position(|&b| b == b'\n') {
            let line = &self.partial[start..start + i];
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            lines.push(String::from_utf8_lossy(line).into_owned());
            start += i + 1;
        }
        self.partial.drain(..start);
        lines
    }
}

/// A deck Hearthstone logged when you hit Play.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoggedDeck {
    pub name: String,
    pub code: String,
}

/// Reads Decks.log, which (once enabled) contains, every time you queue:
///
/// ```text
/// I 21:34:49.37 Finding Game With Deck:
/// I 21:34:49.37 ### Big Priest
/// I 21:34:49.37 # Deck ID: 1234567890
/// I 21:34:49.37 AAECAa0GBp...
/// ```
#[derive(Default)]
pub struct DecksLogParser {
    in_deck: bool,
    name: Option<String>,
}

impl DecksLogParser {
    pub fn feed(&mut self, line: &str) -> Option<LoggedDeck> {
        let body = strip_level_and_time(line).trim();
        if body.ends_with("With Deck:") {
            self.in_deck = true;
            self.name = None;
            return None;
        }
        if !self.in_deck {
            return None;
        }
        if let Some(name) = body.strip_prefix("###") {
            self.name = Some(name.trim().to_string());
            return None;
        }
        if body.starts_with('#') {
            return None;
        }
        self.in_deck = false;
        let name = self.name.take().unwrap_or_else(|| "Deck".into());
        (!body.is_empty()).then(|| LoggedDeck { name, code: body.to_string() })
    }
}

/// `"I 21:34:49.3723509 text"` -> `"text"`.
fn strip_level_and_time(line: &str) -> &str {
    let mut parts = line.splitn(3, ' ');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(level), Some(time), Some(rest))
            if level.len() == 1 && time.contains(':') =>
        {
            rest
        }
        _ => line,
    }
}

pub fn log_config_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|d| PathBuf::from(d).join("Blizzard").join("Hearthstone").join("log.config"))
}

/// Makes sure Hearthstone writes the logs we read. Only appends missing sections
/// (keeping a `.bak` of the old file), so settings written by other trackers stay.
/// Returns the sections it added; Hearthstone must be restarted to pick them up.
pub fn ensure_log_config() -> Result<Vec<&'static str>, String> {
    let path = log_config_path().ok_or("LOCALAPPDATA is not set")?;
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    let has = |section: &str| {
        let header = format!("[{section}]");
        existing.lines().any(|l| l.trim().eq_ignore_ascii_case(&header))
    };

    let mut added = Vec::new();
    let mut text = String::new();
    for (section, verbose) in [("Power", true), ("Decks", false)] {
        if !has(section) {
            let verbose = if verbose { "True" } else { "False" };
            text += &format!(
                "[{section}]\nLogLevel=1\nFilePrinting=True\nConsolePrinting=False\nScreenPrinting=False\nVerbose={verbose}\n"
            );
            added.push(section);
        }
    }
    if added.is_empty() {
        return Ok(added);
    }

    if path.exists() {
        std::fs::copy(&path, path.with_extension("config.bak"))
            .map_err(|e| format!("couldn't back up log.config: {e}"))?;
    } else if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut out = existing;
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out += &text;
    std::fs::write(&path, out).map_err(|e| format!("couldn't update log.config: {e}"))?;
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_queued_deck() {
        let mut p = DecksLogParser::default();
        let lines = [
            "I 21:34:49.37 Deck Contents Received:",
            "I 21:34:49.37 ### Not this one",
            "I 21:34:49.37 AAAA",
            "I 21:35:01.11 Finding Game With Deck:",
            "I 21:35:01.11 ### Big Priest",
            "I 21:35:01.11 # Deck ID: 1234567890",
            "I 21:35:01.11 AAECAa0GBp",
        ];
        let found: Vec<_> = lines.iter().filter_map(|l| p.feed(l)).collect();
        assert_eq!(
            found,
            vec![LoggedDeck { name: "Big Priest".into(), code: "AAECAa0GBp".into() }]
        );
    }

    #[test]
    fn tail_handles_partial_lines_and_truncation() {
        let dir = std::env::temp_dir().join(format!("hs-tracker-tail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Power.log");
        std::fs::write(&path, "one\r\ntw").unwrap();
        let mut t = Tail::new(path.clone());
        assert_eq!(t.poll(), vec!["one"]);
        std::fs::write(&path, "one\r\ntwo\nthree\n").unwrap();
        assert_eq!(t.poll(), vec!["two", "three"]);
        std::fs::write(&path, "new\n").unwrap();
        assert_eq!(t.poll(), vec!["new"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
