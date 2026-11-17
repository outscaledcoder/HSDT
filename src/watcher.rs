//! Background work: loading card data and following the logs.

use crate::cards::{self, CardDb};
use crate::deckstring;
use crate::game::Game;
use crate::logs::{self, DecksLogParser, Tail};
use crate::power;
use crate::tracker::ActiveDeck;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub enum DbState {
    Loading,
    Ready,
    Failed(String),
}

/// Everything the UI draws from. The watcher thread writes it, the UI reads it.
pub struct Shared {
    pub db: Arc<CardDb>,
    pub db_state: DbState,
    pub game: Game,
    pub deck: Option<ActiveDeck>,
    /// The Power.log being followed, once found.
    pub log_file: Option<PathBuf>,
    pub searched_for_logs: bool,
    /// One-off messages for the user, e.g. that log.config was changed.
    pub notes: Vec<String>,
}

impl Shared {
    pub fn new() -> Self {
        Shared {
            db: Arc::new(CardDb::default()),
            db_state: DbState::Loading,
            game: Game::default(),
            deck: None,
            log_file: None,
            searched_for_logs: false,
            notes: Vec::new(),
        }
    }

    /// Switches the tracked deck and remembers it on disk straight away, so it
    /// survives the tracker being killed rather than closed.
    pub fn set_deck(&mut self, deck: Option<ActiveDeck>) {
        let path = saved_deck_path();
        match &deck {
            Some(d) => {
                let _ = std::fs::create_dir_all(cards::data_dir());
                let _ = std::fs::write(&path, format!("### {}\n{}\n", d.name, d.code));
            }
            None => {
                let _ = std::fs::remove_file(&path);
            }
        }
        self.deck = deck;
    }
}

fn saved_deck_path() -> PathBuf {
    cards::data_dir().join("deck.txt")
}

/// The deck from the last session, if any.
pub fn saved_deck() -> Option<ActiveDeck> {
    let text = std::fs::read_to_string(saved_deck_path()).ok()?;
    let (name, code, deck) = deckstring::parse_pasted(&text).ok()?;
    Some(ActiveDeck { name: name.unwrap_or_else(|| "My deck".into()), code, deck })
}

pub type SharedState = Arc<Mutex<Shared>>;

#[derive(Default, Clone)]
pub struct Options {
    /// Hearthstone install folder, if not in a standard place.
    pub hs_dir: Option<PathBuf>,
    /// Follow this file instead of finding the current Power.log.
    pub power_log: Option<PathBuf>,
}

pub fn load_cards(shared: SharedState, refresh: bool, repaint: impl Fn() + Send + 'static) {
    shared.lock().unwrap().db_state = DbState::Loading;
    thread::spawn(move || {
        let result = CardDb::load(refresh);
        {
            let mut s = shared.lock().unwrap();
            match result {
                Ok(db) => {
                    s.db = Arc::new(db);
                    s.db_state = DbState::Ready;
                }
                Err(e) => s.db_state = DbState::Failed(e),
            }
        }
        repaint();
    });
}

pub fn spawn(shared: SharedState, opts: Options, repaint: impl Fn() + Send + 'static) {
    thread::spawn(move || follow_logs(shared, opts, repaint));
}

fn follow_logs(shared: SharedState, opts: Options, repaint: impl Fn()) {
    match logs::ensure_log_config() {
        Ok(added) if !added.is_empty() => shared.lock().unwrap().notes.push(format!(
            "Turned on {} logging in Hearthstone's log.config. Restart Hearthstone if it's open.",
            added.join(" and ")
        )),
        Err(e) => shared.lock().unwrap().notes.push(e),
        Ok(_) => {}
    }

    let mut power: Option<Tail> = None;
    let mut decks: Option<Tail> = None;
    let mut deck_parser = DecksLogParser::default();
    let mut root: Option<PathBuf> = None;
    let mut last_scan: Option<Instant> = None;

    if let Some(file) = &opts.power_log {
        power = Some(Tail::new(file.clone()));
        decks = file.parent().map(|d| Tail::new(d.join("Decks.log")));
        let mut s = shared.lock().unwrap();
        s.log_file = Some(file.clone());
        s.searched_for_logs = true;
    }

    loop {
        // Hearthstone starts a new log folder each launch, so keep looking for the newest.
        if opts.power_log.is_none() && last_scan.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
            last_scan = Some(Instant::now());
            if root.is_none() {
                root = logs::find_logs_root(opts.hs_dir.as_deref());
            }
            let found = root.as_ref().map(|r| logs::current_log_dir(r).join("Power.log"));
            if let Some(path) = found.filter(|p| power.as_ref().map(Tail::path) != Some(p.as_path())) {
                let dir = path.parent().map(PathBuf::from).unwrap_or_default();
                power = Some(Tail::new(path.clone()));
                decks = Some(Tail::new(dir.join("Decks.log")));
                deck_parser = DecksLogParser::default();
                shared.lock().unwrap().log_file = Some(path);
                repaint();
            }
            let mut s = shared.lock().unwrap();
            if !s.searched_for_logs {
                s.searched_for_logs = true;
                drop(s);
                repaint();
            }
        }

        let mut changed = false;

        if let Some(tail) = decks.as_mut() {
            for line in tail.poll() {
                let Some(found) = deck_parser.feed(&line) else { continue };
                let mut s = shared.lock().unwrap();
                match deckstring::decode(&found.code) {
                    Ok(deck) => s.set_deck(Some(ActiveDeck { name: found.name, code: found.code, deck })),
                    Err(e) => s.notes.push(format!("Couldn't read the deck Hearthstone logged: {e}")),
                }
                changed = true;
            }
        }

        if let Some(tail) = power.as_mut() {
            let lines = tail.poll();
            if !lines.is_empty() {
                // Parse outside the lock; catching up on a long log can take a moment.
                let events: Vec<_> = lines.iter().filter_map(|l| power::parse_line(l)).collect();
                let mut s = shared.lock().unwrap();
                for ev in events {
                    s.game.apply(ev);
                }
                changed = true;
            }
        }

        if changed {
            repaint();
        }
        thread::sleep(Duration::from_millis(100));
    }
}
