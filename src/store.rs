//! Decks and game history, kept as JSON files in the data folder.

use crate::cards::data_dir;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StoredDeck {
    pub id: u64,
    /// Hearthstone's own id for the deck (from Decks.log), if it came from the game.
    pub hs_deck_id: Option<u64>,
    pub name: String,
    pub code: String,
    /// e.g. "WARRIOR".
    pub class: String,
    pub archived: bool,
    /// "2026-11-17 22:53:03"
    pub created: String,
    /// Earlier lists of this deck, oldest first.
    pub versions: Vec<DeckVersion>,
    /// "hearthstone", "pasted", "hdt"
    pub source: String,
    /// The name Hearthstone last gave the deck, so a rename made here survives
    /// Hearthstone listing the deck again.
    pub hs_name: String,
    pub notes: String,
    pub tags: Vec<String>,
    /// The page it was imported from ("FROM WEB"), to open or import again.
    pub url: String,
    /// "" for a Constructed deck, "arena", "brawl" or "dungeon" (HDT's deck types).
    pub kind: String,
    /// When its list or name was last changed here, "2026-11-17 22:53:03".
    pub edited: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeckVersion {
    pub code: String,
    /// When it was replaced by the next version.
    pub until: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameResult {
    Win,
    Loss,
    Tie,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameRecord {
    pub id: u64,
    /// Identifies the game so re-reading a log doesn't record it twice.
    pub key: String,
    /// Local start time, "2026-11-17 21:36:14".
    pub start: String,
    pub duration_secs: u32,
    /// GT_RANKED, GT_CASUAL, GT_VS_AI, GT_ARENA, GT_BATTLEGROUNDS, ...
    pub game_type: String,
    /// FT_STANDARD, FT_WILD, ...
    pub format: String,
    pub result: GameResult,
    pub conceded: bool,
    pub player_name: String,
    pub opponent_name: String,
    /// e.g. "WARRIOR"
    pub player_class: String,
    pub opponent_class: String,
    pub player_hero: String,
    pub opponent_hero: String,
    /// `Some(false)` means you had The Coin.
    pub went_first: Option<bool>,
    /// Your turns (Hearthstone's turn counter / 2, rounded up).
    pub turns: u32,
    pub deck_id: Option<u64>,
    pub deck_name: String,
    pub deck_code: String,
    /// Cards the opponent revealed, with repeats.
    pub opponent_cards: Vec<String>,
    /// Your own cards seen from your deck (drawn, played…), with repeats: HDT's
    /// "Import from last game".
    pub player_cards: Vec<String>,
    /// Your opening hand from your deck (not The Coin): what the mulligan offered, what
    /// of it you kept, and what you drew in place of the rest. For the mulligan guide.
    pub mulligan_offered: Vec<String>,
    pub mulligan_kept: Vec<String>,
    pub mulligan_drawn: Vec<String>,
    pub note: String,
    /// File name under `replays/`, if the game's log was kept.
    pub replay: String,
    /// Battlegrounds finishing place.
    pub placement: Option<u32>,
    /// Battlegrounds: your board as the game ended, left to right.
    pub bg_board: Vec<String>,
    /// Battlegrounds: the lobby's tribes.
    pub bg_tribes: Vec<String>,
    /// Battlegrounds Duos.
    pub duos: bool,
    /// "tracker" or "hdt".
    pub source: String,
}

impl GameRecord {
    pub fn is_battlegrounds(&self) -> bool {
        self.game_type.contains("BATTLEGROUNDS")
    }
}

/// What an Arena run gave (HDT's Arena reward dialog).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ArenaReward {
    /// The run's first game's start, which names the run.
    pub run: String,
    pub gold: u32,
    pub dust: u32,
    pub packs: u32,
    /// Cards won, as written.
    pub cards: String,
}

#[derive(Debug, Default)]
pub struct Store {
    pub decks: Vec<StoredDeck>,
    pub games: Vec<GameRecord>,
    /// Hearthstone's ids of decks the user deleted here. Hearthstone lists every
    /// deck each launch; these aren't added back unless the user queues with one.
    pub deleted_hs_decks: Vec<u64>,
    pub arena_rewards: Vec<ArenaReward>,
}

/// Writes the whole file or nothing: to a temporary file first, then renamed over
/// the old one. Each write gets its own temporary file, so two threads saving the
/// same file (settings, say) can't trample each other's half-written copy.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension(format!("{}.{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    std::fs::write(&tmp, bytes).map_err(|e| format!("couldn't write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("couldn't replace {}: {e}", path.display())
    })
}

/// Notepad and PowerShell like to start UTF-8 files with a byte-order mark.
pub fn strip_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes)
}

fn load_json<T: for<'de> Deserialize<'de> + Default>(name: &str) -> T {
    std::fs::read(data_dir().join(name))
        .ok()
        .and_then(|b| serde_json::from_slice(strip_bom(&b)).ok())
        .unwrap_or_default()
}

impl Store {
    pub fn load() -> Store {
        Store {
            decks: load_json("decks.json"),
            games: load_json("games.json"),
            deleted_hs_decks: load_json("deleted_decks.json"),
            arena_rewards: load_json("arena_rewards.json"),
        }
    }

    pub fn save_arena_rewards(&self) -> Result<(), String> {
        let json = serde_json::to_vec_pretty(&self.arena_rewards).map_err(|e| e.to_string())?;
        write_atomic(&data_dir().join("arena_rewards.json"), &json)
    }

    pub fn arena_reward(&self, run: &str) -> Option<&ArenaReward> {
        self.arena_rewards.iter().find(|r| r.run == run)
    }

    pub fn save_decks(&self) -> Result<(), String> {
        let json = serde_json::to_vec_pretty(&self.decks).map_err(|e| e.to_string())?;
        write_atomic(&data_dir().join("decks.json"), &json)?;
        let deleted = serde_json::to_vec_pretty(&self.deleted_hs_decks).map_err(|e| e.to_string())?;
        write_atomic(&data_dir().join("deleted_decks.json"), &deleted)
    }

    pub fn save_games(&self) -> Result<(), String> {
        let json = serde_json::to_vec_pretty(&self.games).map_err(|e| e.to_string())?;
        write_atomic(&data_dir().join("games.json"), &json)
    }

    pub fn deck(&self, id: u64) -> Option<&StoredDeck> {
        self.decks.iter().find(|d| d.id == id)
    }

    pub fn deck_mut(&mut self, id: u64) -> Option<&mut StoredDeck> {
        self.decks.iter_mut().find(|d| d.id == id)
    }

    /// Past every id in use, including deleted decks' that games still point to, so
    /// a new deck never inherits an old one's games.
    fn next_deck_id(&self) -> u64 {
        let decks = self.decks.iter().map(|d| d.id);
        let games = self.games.iter().filter_map(|g| g.deck_id);
        decks.chain(games).max().unwrap_or(0) + 1
    }

    /// Adds a deck or, when it's one of Hearthstone's decks we already know, updates
    /// it (keeping the old list as a version). Returns its id and whether anything changed.
    pub fn upsert_deck(&mut self, mut deck: StoredDeck, now: &str) -> (u64, bool) {
        let existing = match deck.hs_deck_id {
            Some(hs_id) => self.decks.iter_mut().find(|d| d.hs_deck_id == Some(hs_id)),
            None => self.decks.iter_mut().find(|d| d.code == deck.code && d.name == deck.name),
        };
        if let Some(d) = existing {
            let mut changed = false;
            if !deck.code.is_empty() && d.code != deck.code {
                d.versions.push(DeckVersion { code: std::mem::take(&mut d.code), until: now.to_string() });
                d.code = deck.code;
                changed = true;
            }
            // Follow Hearthstone's renames, but keep one made here.
            if deck.hs_deck_id.is_some() && !deck.name.is_empty() && d.hs_name != deck.name {
                let renamed_here = !d.hs_name.is_empty() && d.name != d.hs_name;
                if !renamed_here {
                    d.name = deck.name.clone();
                }
                d.hs_name = deck.name;
                changed = true;
            }
            if d.class.is_empty() && !deck.class.is_empty() {
                d.class = deck.class;
                changed = true;
            }
            return (d.id, changed);
        }
        deck.id = self.next_deck_id();
        if deck.created.is_empty() {
            deck.created = now.to_string();
        }
        if deck.hs_deck_id.is_some() && deck.hs_name.is_empty() {
            deck.hs_name = deck.name.clone();
        }
        let id = deck.id;
        self.decks.push(deck);
        (id, true)
    }

    /// Adds a deck as a new one, whatever is already there (the deck editor's "save as
    /// new deck", clones), and returns its id.
    pub fn add_deck(&mut self, mut deck: StoredDeck, now: &str) -> u64 {
        deck.id = self.next_deck_id();
        if deck.created.is_empty() {
            deck.created = now.to_string();
        }
        deck.edited = now.to_string();
        let id = deck.id;
        self.decks.push(deck);
        id
    }

    pub fn delete_deck(&mut self, id: u64) {
        if let Some(hs_id) = self.deck(id).and_then(|d| d.hs_deck_id) {
            if !self.deleted_hs_decks.contains(&hs_id) {
                self.deleted_hs_decks.push(hs_id);
            }
        }
        self.decks.retain(|d| d.id != id);
    }

    /// Adds a game unless one with the same key is already there.
    pub fn add_game(&mut self, mut game: GameRecord) -> Option<u64> {
        if !game.key.is_empty() && self.games.iter().any(|g| g.key == game.key) {
            return None;
        }
        game.id = self.games.iter().map(|g| g.id).max().unwrap_or(0) + 1;
        let id = game.id;
        self.games.push(game);
        Some(id)
    }

    pub fn game_mut(&mut self, id: u64) -> Option<&mut GameRecord> {
        self.games.iter_mut().find(|g| g.id == id)
    }

    pub fn delete_game(&mut self, id: u64) {
        if let Some(g) = self.games.iter().find(|g| g.id == id) {
            if !g.replay.is_empty() {
                let _ = std::fs::remove_file(replay_dir().join(&g.replay));
            }
        }
        self.games.retain(|g| g.id != id);
    }

    /// (wins, losses) with a deck.
    pub fn deck_record(&self, deck_id: u64) -> (u32, u32) {
        self.games.iter().filter(|g| g.deck_id == Some(deck_id)).fold((0, 0), |(w, l), g| {
            match g.result {
                GameResult::Win => (w + 1, l),
                GameResult::Loss => (w, l + 1),
                _ => (w, l),
            }
        })
    }
}

/// One Arena run: a drafted deck played until it's out of lives or wins.
#[derive(Debug)]
pub struct ArenaRun<'a> {
    pub class: String,
    pub games: Vec<&'a GameRecord>,
    pub wins: u32,
    pub losses: u32,
}

impl ArenaRun<'_> {
    /// The run's name: its first game's start.
    pub fn key(&self) -> &str {
        self.games.first().map_or("", |g| g.start.as_str())
    }

    /// A run ends at 3 losses or 12 wins.
    pub fn finished(&self) -> bool {
        self.losses >= 3 || self.wins >= 12
    }
}

/// Arena runs, oldest first, pieced together from the game history. The logs don't
/// say when a draft starts, so a run is the Arena games played with one class (in
/// one kind of Arena) until it's over.
pub fn arena_runs<'a>(games: impl IntoIterator<Item = &'a GameRecord>) -> Vec<ArenaRun<'a>> {
    let mut games: Vec<&GameRecord> = games.into_iter().filter(|g| g.game_type.contains("ARENA")).collect();
    games.sort_by(|a, b| a.start.cmp(&b.start));
    let mut runs: Vec<ArenaRun> = Vec::new();
    // The open run in each kind of Arena (normal, Underground), by index into `runs`.
    let mut open: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for g in games {
        let current = open.get(g.game_type.as_str()).copied().filter(|&i| runs[i].class == g.player_class && !runs[i].finished());
        let i = current.unwrap_or_else(|| {
            runs.push(ArenaRun { class: g.player_class.clone(), games: Vec::new(), wins: 0, losses: 0 });
            runs.len() - 1
        });
        open.insert(g.game_type.as_str(), i);
        let run = &mut runs[i];
        run.games.push(g);
        match g.result {
            GameResult::Win => run.wins += 1,
            GameResult::Loss => run.losses += 1,
            _ => {}
        }
    }
    runs
}

/// "2026-11-30 14:02:07" as seconds since 1970 (local time, as written).
pub fn stamp_secs(stamp: &str) -> Option<i64> {
    let (y, m, d) = (stamp.get(0..4)?.parse::<i64>().ok()?, stamp.get(5..7)?.parse::<i64>().ok()?, stamp.get(8..10)?.parse::<i64>().ok()?);
    let (h, mi, s) = (stamp.get(11..13)?.parse::<i64>().ok()?, stamp.get(14..16)?.parse::<i64>().ok()?, stamp.get(17..19).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0));
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + h * 3600 + mi * 60 + s)
}

/// HDT's Battlegrounds session: the latest run of Battlegrounds games (Duos or not,
/// as the latest) with less than two hours between one's end and the next's start,
/// none before `since` (the session was reset then); empty once two hours have passed
/// since the last one. Oldest first.
pub fn bg_session<'a>(games: &'a [GameRecord], now: &str, since: &str) -> Vec<&'a GameRecord> {
    const GAP: i64 = 2 * 3600;
    let mut bg: Vec<&GameRecord> = games.iter().filter(|g| g.is_battlegrounds() && g.start.as_str() >= since).collect();
    bg.sort_by(|a, b| a.start.cmp(&b.start));
    let Some(last) = bg.last() else { return Vec::new() };
    let end = |g: &GameRecord| stamp_secs(&g.start).map(|s| s + i64::from(g.duration_secs));
    if stamp_secs(now).zip(end(last)).is_some_and(|(n, e)| n - e >= GAP) {
        return Vec::new();
    }
    let duos = last.duos;
    let mut start = bg.len() - 1;
    while start > 0 {
        let (before, after) = (bg[start - 1], bg[start]);
        let gap = stamp_secs(&after.start).zip(end(before)).map(|(s, e)| s - e);
        if before.duos != duos || gap.is_none_or(|g| g >= GAP) {
            break;
        }
        start -= 1;
    }
    bg.split_off(start)
}

pub fn replay_dir() -> std::path::PathBuf {
    data_dir().join("replays")
}

/// Saves a game's log lines gzipped; returns the file name.
pub fn save_replay(id: u64, lines: &[String]) -> Result<String, String> {
    use std::io::Write;
    let name = format!("game-{id}.log.gz");
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    for line in lines {
        gz.write_all(line.as_bytes()).and_then(|_| gz.write_all(b"\n")).map_err(|e| e.to_string())?;
    }
    let bytes = gz.finish().map_err(|e| e.to_string())?;
    write_atomic(&replay_dir().join(&name), &bytes)?;
    Ok(name)
}

pub fn load_replay(name: &str) -> Result<String, String> {
    use std::io::Read;
    let file = std::fs::File::open(replay_dir().join(name)).map_err(|e| e.to_string())?;
    let mut text = String::new();
    flate2::read::GzDecoder::new(file).read_to_string(&mut text).map_err(|e| e.to_string())?;
    Ok(text)
}

#[cfg(test)]
mod session_tests {
    use super::*;

    fn bg(start: &str, minutes: u32, duos: bool) -> GameRecord {
        GameRecord { start: start.into(), duration_secs: minutes * 60, game_type: "GT_BATTLEGROUNDS".into(), duos, ..GameRecord::default() }
    }

    #[test]
    fn times_read_as_seconds() {
        assert_eq!(stamp_secs("1970-01-01 00:00:10"), Some(10));
        assert_eq!(stamp_secs("2026-11-30 14:00:00").unwrap() - stamp_secs("2026-11-29 14:00:00").unwrap(), 86_400);
        assert_eq!(stamp_secs("2024-03-01 00:00:00").unwrap() - stamp_secs("2024-02-28 00:00:00").unwrap(), 2 * 86_400, "leap year");
    }

    /// The session is the latest games with less than two hours between them, as HDT
    /// has it; reset, or two hours after the last, it starts over.
    #[test]
    fn the_session_is_the_latest_run_of_games() {
        let games = vec![
            bg("2026-11-29 20:00:00", 20, false),
            bg("2026-11-30 10:00:00", 20, false),
            bg("2026-11-30 11:00:00", 25, false),
            GameRecord { start: "2026-11-30 11:30:00".into(), game_type: "GT_RANKED".into(), ..GameRecord::default() },
            bg("2026-11-30 12:30:00", 30, false),
        ];
        let starts = |v: Vec<&GameRecord>| v.iter().map(|g| g.start.clone()).collect::<Vec<_>>();
        assert_eq!(starts(bg_session(&games, "2026-11-30 13:10:00", "")), ["2026-11-30 10:00:00", "2026-11-30 11:00:00", "2026-11-30 12:30:00"]);
        assert_eq!(starts(bg_session(&games, "2026-11-30 13:10:00", "2026-11-30 10:30:00")), ["2026-11-30 11:00:00", "2026-11-30 12:30:00"]);
        assert!(bg_session(&games, "2026-11-30 15:30:00", "").is_empty(), "two hours after the last game");
        let mut duos = games.clone();
        duos.push(bg("2026-11-30 13:05:00", 20, true));
        assert_eq!(starts(bg_session(&duos, "2026-11-30 13:30:00", "")), ["2026-11-30 13:05:00"], "Duos is a session of its own");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hearthstone_decks_are_updated_not_duplicated() {
        let mut store = Store::default();
        let deck = |code: &str| StoredDeck {
            hs_deck_id: Some(42),
            name: "Warrior".into(),
            code: code.into(),
            ..Default::default()
        };
        let (id, changed) = store.upsert_deck(deck("AAA"), "day 1");
        assert!(changed);
        let (same, changed) = store.upsert_deck(deck("AAA"), "day 2");
        assert_eq!((same, changed), (id, false));
        let (same, changed) = store.upsert_deck(deck("BBB"), "day 3");
        assert_eq!((same, changed), (id, true));
        let d = store.deck(id).unwrap();
        assert_eq!(d.code, "BBB");
        assert_eq!(d.versions, vec![DeckVersion { code: "AAA".into(), until: "day 3".into() }]);
        assert_eq!(store.decks.len(), 1);
    }

    #[test]
    fn arena_runs_end_at_three_losses_or_a_new_class() {
        let game = |n: u32, class: &str, result: GameResult| GameRecord {
            start: format!("2026-11-{n:02} 12:00:00"),
            game_type: "GT_ARENA".into(),
            player_class: class.into(),
            result,
            ..Default::default()
        };
        use GameResult::{Loss as L, Win as W};
        let games = vec![
            game(1, "MAGE", W),
            game(2, "MAGE", L),
            game(3, "MAGE", L),
            game(4, "MAGE", L),
            game(5, "MAGE", W), // fourth game after three losses: a new Mage run
            game(6, "ROGUE", W), // new class: the Mage run was abandoned
            game(7, "ROGUE", W),
            GameRecord { game_type: "GT_RANKED".into(), ..game(8, "ROGUE", L) },
        ];
        let runs = arena_runs(&games);
        let summary: Vec<_> = runs.iter().map(|r| (r.class.as_str(), r.wins, r.losses, r.finished())).collect();
        assert_eq!(summary, vec![("MAGE", 1, 3, true), ("MAGE", 1, 0, false), ("ROGUE", 2, 0, false)]);
    }

    #[test]
    fn deleted_decks_dont_pass_on_their_id_or_name() {
        let mut store = Store::default();
        let hs_deck = |name: &str| StoredDeck { hs_deck_id: Some(9), name: name.into(), code: "AAA".into(), ..Default::default() };
        let (id, _) = store.upsert_deck(hs_deck("Hearthstone name"), "day 1");
        // Renamed here: Hearthstone listing the deck again doesn't undo it...
        store.deck_mut(id).unwrap().name = "My name".into();
        store.upsert_deck(hs_deck("Hearthstone name"), "day 2");
        assert_eq!(store.deck(id).unwrap().name, "My name");
        // ...but a rename in Hearthstone is still noticed.
        store.upsert_deck(hs_deck("New Hearthstone name"), "day 3");
        assert_eq!(store.deck(id).unwrap().hs_name, "New Hearthstone name");

        store.games.push(GameRecord { deck_id: Some(id), ..Default::default() });
        store.delete_deck(id);
        assert_eq!(store.deleted_hs_decks, vec![9]);
        let (new_id, _) = store.upsert_deck(StoredDeck { name: "Pasted".into(), code: "BBB".into(), ..Default::default() }, "day 4");
        assert_ne!(new_id, id, "the old deck's games mustn't be credited to the new one");
        assert_eq!(store.deck_record(new_id), (0, 0));
    }

    #[test]
    fn games_are_recorded_once() {
        let mut store = Store::default();
        let game = GameRecord { key: "k".into(), ..Default::default() };
        assert_eq!(store.add_game(game.clone()), Some(1));
        assert_eq!(store.add_game(game), None);
    }
}
