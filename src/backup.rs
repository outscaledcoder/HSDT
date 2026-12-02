//! Backups of the decks, games and settings, as HDT makes them: one on the first start
//! of each day (the last seven kept), and any made by hand. Each is a folder under
//! `backups\` holding copies of the data files.

use crate::cards::data_dir;
use std::path::PathBuf;

/// The files a backup holds.
const FILES: [&str; 5] = ["decks.json", "games.json", "deleted_decks.json", "settings.json", "arena_rewards.json"];

/// How many daily backups are kept (HDT: 7).
const KEEP_DAILY: usize = 7;

pub fn dir() -> PathBuf {
    data_dir().join("backups")
}

/// A backup: its folder's name, when it was made ("2026-11-30 14:02") and its size.
#[derive(Debug, Clone, PartialEq)]
pub struct Backup {
    pub name: String,
    pub made: String,
    pub bytes: u64,
    pub daily: bool,
}

/// Every backup, newest first.
pub fn list() -> Vec<Backup> {
    let Ok(entries) = std::fs::read_dir(dir()) else { return Vec::new() };
    let mut out: Vec<Backup> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let stamp = name.strip_prefix("daily ").or_else(|| name.strip_prefix("backup "))?.to_string();
            let bytes = std::fs::read_dir(e.path()).ok()?.flatten().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum();
            // "2026-11-30 1402" -> "2026-11-30 14:02"
            let made = match stamp.split_once(' ') {
                Some((day, time)) if time.len() >= 4 => format!("{day} {}:{}", &time[..2], &time[2..4]),
                _ => stamp.clone(),
            };
            Some(Backup { daily: name.starts_with("daily "), name, made, bytes })
        })
        .collect();
    out.sort_by(|a, b| b.made.cmp(&a.made).then_with(|| b.name.cmp(&a.name)));
    out
}

/// Copies the data files into a new backup folder; `daily` ones are the automatic ones.
pub fn create(daily: bool, now: &str) -> Result<String, String> {
    // "2026-11-30 14:02:07" -> "2026-11-30 140207"
    let stamp = now.replace(':', "");
    let mut name = format!("{} {stamp}", if daily { "daily" } else { "backup" });
    let mut n = 2;
    while dir().join(&name).exists() {
        name = format!("{} {stamp} ({n})", if daily { "daily" } else { "backup" });
        n += 1;
    }
    let target = dir().join(&name);
    std::fs::create_dir_all(&target).map_err(|e| format!("couldn't make {}: {e}", target.display()))?;
    for file in FILES {
        let from = data_dir().join(file);
        if from.exists() {
            std::fs::copy(&from, target.join(file)).map_err(|e| format!("couldn't back up {file}: {e}"))?;
        }
    }
    Ok(name)
}

/// The day's automatic backup, made on the first start of each day; the oldest daily
/// ones beyond seven are removed.
pub fn daily(now: &str) -> Result<(), String> {
    let today = now.get(..10).unwrap_or(now);
    let backups = list();
    if backups.iter().any(|b| b.daily && b.made.starts_with(today)) {
        return Ok(());
    }
    // Nothing worth keeping yet.
    if !data_dir().join("decks.json").exists() && !data_dir().join("games.json").exists() {
        return Ok(());
    }
    create(true, now)?;
    for old in list().into_iter().filter(|b| b.daily).skip(KEEP_DAILY) {
        let _ = std::fs::remove_dir_all(dir().join(&old.name));
    }
    Ok(())
}

/// Puts a backup's files back in place of the current ones (after backing those up).
pub fn restore(name: &str, now: &str) -> Result<(), String> {
    let source = dir().join(name);
    if !source.is_dir() {
        return Err(format!("there's no backup \"{name}\""));
    }
    create(false, now)?;
    for file in FILES {
        let from = source.join(file);
        if from.exists() {
            let bytes = std::fs::read(&from).map_err(|e| format!("couldn't read {}: {e}", from.display()))?;
            crate::store::write_atomic(&data_dir().join(file), &bytes)?;
        }
    }
    Ok(())
}

pub fn delete(name: &str) -> Result<(), String> {
    // Only folders inside the backups folder.
    if name.contains(['/', '\\']) || name.starts_with('.') {
        return Err("not a backup".into());
    }
    std::fs::remove_dir_all(dir().join(name)).map_err(|e| e.to_string())
}
