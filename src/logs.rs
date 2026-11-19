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

/// A deck Hearthstone wrote to Decks.log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoggedDeck {
    pub name: String,
    pub code: String,
    /// Hearthstone's id for the deck.
    pub deck_id: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecksLogEvent {
    /// One of your decks, from the list Hearthstone logs when it loads your collection.
    Listed(LoggedDeck),
    /// The deck you just queued with.
    Queued(LoggedDeck),
}

#[derive(Default, PartialEq)]
enum DeckSection {
    #[default]
    None,
    Listing,
    Queued,
}

/// Reads Decks.log. Once enabled, Hearthstone writes your decks when it loads them,
/// and the deck you queue with every time you press Play:
///
/// ```text
/// I 22:52:57.72 Deck Contents Received:
/// I 22:53:03.11 ### Custom Warrior
/// I 22:53:03.11 # Deck ID: 2781329469
/// I 22:53:03.11 AAEBAQce1/kD...
/// I 22:57:15.99 Finding Game With Deck:
/// I 22:57:15.99 ### Custom Warrior
/// I 22:57:15.99 # Deck ID: 2781329469
/// I 22:57:15.99 AAEBAQce1/kD...
/// ```
#[derive(Default)]
pub struct DecksLogParser {
    section: DeckSection,
    name: Option<String>,
    deck_id: Option<u64>,
}

impl DecksLogParser {
    pub fn feed(&mut self, line: &str) -> Option<DecksLogEvent> {
        let body = strip_level_and_time(line).trim();
        if body.ends_with("Deck Contents Received:") || body.ends_with("With Deck:") {
            self.section = if body.ends_with("With Deck:") { DeckSection::Queued } else { DeckSection::Listing };
            self.name = None;
            self.deck_id = None;
            return None;
        }
        if self.section == DeckSection::None || body.is_empty() {
            return None;
        }
        if let Some(name) = body.strip_prefix("###") {
            self.name = Some(name.trim().to_string());
            return None;
        }
        if let Some(id) = body.strip_prefix("# Deck ID:") {
            self.deck_id = id.trim().parse().ok();
            return None;
        }
        if body.starts_with('#') {
            return None;
        }
        if !looks_like_deck_code(body) {
            self.section = DeckSection::None;
            return None;
        }
        let deck = LoggedDeck {
            name: self.name.take().unwrap_or_else(|| "Deck".into()),
            code: body.to_string(),
            deck_id: self.deck_id.take(),
        };
        match std::mem::take(&mut self.section) {
            DeckSection::Listing => {
                self.section = DeckSection::Listing;
                Some(DecksLogEvent::Listed(deck))
            }
            _ => Some(DecksLogEvent::Queued(deck)),
        }
    }
}

fn looks_like_deck_code(s: &str) -> bool {
    s.len() >= 12 && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '='))
}

/// A calendar date.
pub type Date = (i32, u32, u32);

/// When a log folder was started: "Hearthstone_2026_11_17_23_29_32" ->
/// ((2026, 11, 17), seconds since midnight).
pub fn session_start(dir: &Path) -> Option<(Date, f64)> {
    let name = dir.file_name()?.to_str()?;
    let parts: Vec<u32> = name.strip_prefix("Hearthstone_")?.split('_').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    match parts[..] {
        [y, mo, d, h, mi, s] => Some(((y as i32, mo, d), f64::from(h * 3600 + mi * 60 + s))),
        _ => None,
    }
}

/// "2026-11-17 21:36:14" for a time in seconds since midnight of `date` (may run
/// past 24 hours into the next days).
pub fn format_datetime(date: Date, seconds: f64) -> String {
    let (y, m, d) = add_days(date, (seconds / 86400.0).floor() as i64);
    let s = seconds.rem_euclid(86400.0) as u32;
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

pub fn add_days((mut y, mut m, mut d): Date, days: i64) -> Date {
    for _ in 0..days.max(0) {
        d += 1;
        if d > days_in_month(y, m) {
            d = 1;
            m += 1;
            if m > 12 {
                m = 1;
                y += 1;
            }
        }
    }
    (y, m, d)
}

fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        4 | 6 | 9 | 11 => 30,
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        _ => 31,
    }
}

/// The screen Hearthstone just switched to, from LoadingScreen.log:
/// `LoadingScreen.OnSceneLoaded() - prevMode=HUB currMode=GAMEPLAY` -> "GAMEPLAY".
pub fn scene_change(line: &str) -> Option<&str> {
    let body = line.split_once("OnSceneLoaded() - ")?.1;
    let rest = body.split_once("currMode=")?.1;
    Some(rest.split_whitespace().next().unwrap_or(rest))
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
    // LoadingScreen says which screen the game is on (menus, a game, ...).
    for (section, verbose) in [("Power", true), ("Decks", false), ("LoadingScreen", false)] {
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
    fn reads_listed_and_queued_decks() {
        let mut p = DecksLogParser::default();
        let lines = [
            "I 21:34:49.37 Deck Contents Received:",
            "I 21:34:49.37 Deck Contents Received:",
            "I 21:34:49.37 ### Big Priest",
            "I 21:34:49.37 # Deck ID: 1234567890",
            "I 21:34:49.37 AAECAa0GBpXYZ",
            "I 21:34:49.37 ### Quest Rogue",
            "I 21:34:49.37 # Deck ID: 99",
            "I 21:34:49.37 AAECAaIHBjjXYZ",
            "I 21:35:01.11 Finding Game With Deck:",
            "I 21:35:01.11 ### Big Priest",
            "I 21:35:01.11 # Deck ID: 1234567890",
            "I 21:35:01.11 AAECAa0GBpXYZ",
            "I 21:35:02.00 ### not part of anything",
            "I 21:35:02.00 AAECAa0GBpXYZ",
        ];
        let found: Vec<_> = lines.iter().filter_map(|l| p.feed(l)).collect();
        let priest = LoggedDeck { name: "Big Priest".into(), code: "AAECAa0GBpXYZ".into(), deck_id: Some(1234567890) };
        assert_eq!(
            found,
            vec![
                DecksLogEvent::Listed(priest.clone()),
                DecksLogEvent::Listed(LoggedDeck { name: "Quest Rogue".into(), code: "AAECAaIHBjjXYZ".into(), deck_id: Some(99) }),
                DecksLogEvent::Queued(priest),
            ]
        );
    }

    #[test]
    fn dates_from_log_folders() {
        let dir = Path::new(r"C:\HS\Logs\Hearthstone_2026_11_17_23_29_32");
        assert_eq!(session_start(dir), Some(((2026, 11, 17), 84572.0)));
        assert_eq!(format_datetime((2026, 11, 17), 77774.9), "2026-11-17 21:36:14");
        assert_eq!(format_datetime((2026, 12, 31), 86400.0 + 61.0), "2027-01-01 00:01:01");
        assert_eq!(add_days((2028, 2, 28), 1), (2028, 2, 29));
    }

    #[test]
    fn reads_scene_changes() {
        assert_eq!(
            scene_change("D 23:29:54.1048588 LoadingScreen.OnSceneLoaded() - prevMode=LOGIN currMode=GAMEPLAY"),
            Some("GAMEPLAY")
        );
        assert_eq!(scene_change("D 23:29:45.83 LoadingScreen.OnScenePreUnload() - prevMode=LOGIN nextMode=GAMEPLAY m_phase=INVALID"), None);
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
