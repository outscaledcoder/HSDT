//! Background work: loading card data and following Hearthstone's logs.

use crate::cards::{self, CardDb};
use crate::deckstring::{self, DeckCode};
use crate::game::Game;
use crate::logs::{self, Date, DecksLogEvent, DecksLogParser, Tail};
use crate::platform;
use crate::power;
use crate::record;
use crate::settings::Settings;
use crate::store::{self, GameResult, Store, StoredDeck};
use crate::tracker::ActiveDeck;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub enum DbState {
    Loading,
    Ready,
    Failed(String),
}

/// A short message shown on the overlay, e.g. a game result.
pub struct Toast {
    pub text: String,
    pub good: bool,
    pub at: Instant,
}

pub struct LinkedDeck {
    pub name: Option<String>,
    pub deck: DeckCode,
}

/// Everything the UI draws from. The watcher thread writes it, the UI reads it.
pub struct Shared {
    pub db: Arc<CardDb>,
    pub db_state: DbState,
    pub game: Game,
    /// The deck being tracked.
    pub deck: Option<ActiveDeck>,
    /// The opponent's list, pasted by the user; dropped when the game it's for ends.
    pub opponent_deck: Option<LinkedDeck>,
    pub store: Store,
    pub settings: Settings,
    /// The Power.log being followed, once found.
    pub log_file: Option<PathBuf>,
    pub searched_for_logs: bool,
    /// Hearthstone's current screen: HUB, GAMEPLAY, TOURNAMENT, DRAFT, BACON, ...
    pub scene: String,
    /// One-off messages for the user, e.g. that log.config was changed.
    pub notes: Vec<String>,
    pub toasts: Vec<Toast>,
    /// A game just ended and the user wants to be asked for a note.
    pub note_prompt: Option<u64>,
    /// An Arena run just ended (or its rewards are being edited): the run's key.
    pub arena_reward_prompt: Option<String>,
    /// Bob's Buddy's odds for the latest Battlegrounds combat: (game, turn, odds).
    pub bobs_buddy: Option<(u32, u32, crate::bobs_buddy::Outcome)>,
}

impl Shared {
    pub fn new(settings: Settings, store: Store) -> Self {
        Shared {
            db: Arc::new(CardDb::default()),
            db_state: DbState::Loading,
            game: Game::default(),
            deck: None,
            opponent_deck: None,
            store,
            settings,
            log_file: None,
            searched_for_logs: false,
            scene: String::new(),
            notes: Vec::new(),
            toasts: Vec::new(),
            note_prompt: None,
            arena_reward_prompt: None,
            bobs_buddy: None,
        }
    }

    /// Saves a deck (or updates the one Hearthstone knows by the same id) and returns its id.
    pub fn import_deck(&mut self, name: String, code: String, deck: &DeckCode, hs_id: Option<u64>, source: &str) -> u64 {
        let class = self.db.deck_class(deck);
        let now = now_string();
        let (id, changed) = self.store.upsert_deck(
            StoredDeck { hs_deck_id: hs_id, name, code, class, source: source.into(), ..StoredDeck::default() },
            &now,
        );
        if changed {
            if let Err(e) = self.store.save_decks() {
                self.notes.push(e);
            }
        }
        id
    }

    /// Tracks a saved deck from now on.
    pub fn use_deck(&mut self, id: u64) {
        let Some(stored) = self.store.deck(id) else { return };
        match deckstring::decode(&stored.code) {
            Ok(deck) => {
                self.deck = Some(ActiveDeck { name: stored.name.clone(), code: stored.code.clone(), deck, store_id: Some(id) });
                self.settings.active_deck = Some(id);
            }
            Err(e) => self.notes.push(format!("Couldn't read the deck \"{}\": {e}", stored.name)),
        }
        let _ = self.settings.save();
    }

    pub fn clear_deck(&mut self) {
        self.deck = None;
        self.settings.active_deck = None;
        let _ = self.settings.save();
    }

    /// The linked opponent deck, if it may be used in the current game: always in
    /// Friendly games (and before one starts), elsewhere only if the user allowed it.
    pub fn usable_opponent_deck(&self) -> Option<&DeckCode> {
        let linked = self.opponent_deck.as_ref()?;
        let friendly = self.game.game_type.as_deref().is_none_or(|t| t == "GT_VS_FRIEND");
        (friendly || !self.game.active || self.settings.link_opponent_any_mode).then_some(&linked.deck)
    }

    /// Fills in deck classes once card data is available.
    fn fill_deck_classes(&mut self) {
        let mut changed = false;
        for d in self.store.decks.iter_mut().filter(|d| d.class.is_empty()) {
            if let Some(class) = deckstring::decode(&d.code).ok().map(|code| self.db.deck_class(&code)).filter(|c| !c.is_empty()) {
                d.class = class;
                changed = true;
            }
        }
        if changed {
            let _ = self.store.save_decks();
        }
    }
}

/// "2026-11-18 14:03:22", local time.
pub fn now_string() -> String {
    let t = platform::local_time();
    logs::format_datetime((t.year, t.month, t.day), t.seconds)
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
    let locale = {
        let mut s = shared.lock().unwrap();
        s.db_state = DbState::Loading;
        s.settings.language.clone()
    };
    thread::spawn(move || {
        let result = CardDb::load(&locale, refresh);
        {
            let mut s = shared.lock().unwrap();
            match result {
                Ok(db) => {
                    s.db = Arc::new(db);
                    s.db_state = DbState::Ready;
                    s.fill_deck_classes();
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

/// Once: the opening hands of the games recorded before the tracker kept them, read
/// from their saved logs, for the mulligan guide.
pub fn fill_mulligans(shared: SharedState) {
    let todo = {
        let s = shared.lock().unwrap();
        if s.settings.mulligans_from_replays {
            return;
        }
        crate::mulligan::missing(&s.store.games)
    };
    thread::spawn(move || {
        let found: Vec<_> = todo
            .into_iter()
            .filter_map(|(id, file)| Some((id, crate::mulligan::from_log(&store::load_replay(&file).ok()?)?)))
            .collect();
        let mut s = shared.lock().unwrap();
        if !found.is_empty() {
            for (id, hand) in found {
                if let Some(g) = s.store.game_mut(id) {
                    crate::mulligan::set_hand(g, hand);
                }
            }
            if let Err(e) = s.store.save_games() {
                s.notes.push(e);
                return;
            }
        }
        s.settings.mulligans_from_replays = true;
        if let Err(e) = s.settings.save() {
            s.notes.push(e);
        }
    });
}

/// The logs of one Hearthstone launch.
struct Session {
    dir: PathBuf,
    date: Date,
    started_at: f64,
    power: Tail,
    decks: Tail,
    loading: Tail,
    deck_parser: DecksLogParser,
    /// The current game's lines, kept as its replay.
    game_lines: Vec<String>,
    /// The first read of each file is catching up on the past, not live play.
    caught_up: bool,
    /// Games recorded while catching up, saved once it's done rather than after
    /// every game (each save rewrites the whole file).
    unsaved_games: bool,
}

impl Session {
    fn new(dir: &Path, power_log: PathBuf) -> Session {
        let (date, started_at) = logs::session_start(dir).unwrap_or_else(|| {
            let t = platform::local_time();
            ((t.year, t.month, t.day), 0.0)
        });
        Session {
            dir: dir.to_path_buf(),
            date,
            started_at,
            power: Tail::new(power_log),
            decks: Tail::new(dir.join("Decks.log")),
            loading: Tail::new(dir.join("LoadingScreen.log")),
            deck_parser: DecksLogParser::default(),
            game_lines: Vec::new(),
            caught_up: false,
            unsaved_games: false,
        }
    }
}

fn follow_logs(shared: SharedState, opts: Options, repaint: impl Fn()) {
    match logs::ensure_log_config() {
        Ok(added) if !added.is_empty() => shared.lock().unwrap().notes.push(format!(
            "Turned on the {} logs in Hearthstone's log.config. Restart Hearthstone if it's open.",
            added.join(", ")
        )),
        Err(e) => shared.lock().unwrap().notes.push(e),
        Ok(_) => {}
    }

    let mut session: Option<Session> = None;
    let mut root: Option<PathBuf> = None;
    let mut last_scan: Option<Instant> = None;

    if let Some(file) = &opts.power_log {
        let dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
        session = Some(Session::new(&dir, file.clone()));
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
            if let Some(dir) = root.as_ref().map(|r| logs::current_log_dir(r)) {
                if session.as_ref().is_none_or(|s| s.dir != dir) {
                    let power = dir.join("Power.log");
                    let mut s = shared.lock().unwrap();
                    s.log_file = Some(power.clone());
                    // A new launch of Hearthstone: nothing carries over from the last one
                    // (a spectating flag it never cleared, its clock past midnight).
                    s.game = Game::default();
                    drop(s);
                    session = Some(Session::new(&dir, power));
                    repaint();
                }
            }
            let mut s = shared.lock().unwrap();
            if !s.searched_for_logs {
                s.searched_for_logs = true;
                drop(s);
                repaint();
            }
        }

        if let Some(sess) = session.as_mut() {
            let changed = poll_decks(sess, &shared) | poll_scene(sess, &shared) | poll_power(sess, &shared);
            sess.caught_up = true;
            if sess.unsaved_games {
                let mut s = shared.lock().unwrap();
                if let Err(e) = s.store.save_games() {
                    s.notes.push(e);
                }
                sess.unsaved_games = false;
            }
            if changed {
                repaint();
            }
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn poll_decks(sess: &mut Session, shared: &SharedState) -> bool {
    let lines = sess.decks.poll();
    let mut changed = false;
    for line in lines {
        let Some(event) = sess.deck_parser.feed(&line) else { continue };
        let mut s = shared.lock().unwrap();
        let (logged, queued) = match event {
            DecksLogEvent::Listed(d) => (d, false),
            DecksLogEvent::Queued(d) => (d, true),
        };
        if !queued && !s.settings.auto_import_decks {
            continue;
        }
        // A deck the user deleted here stays deleted, unless they queue with it.
        if let Some(hs_id) = logged.deck_id.filter(|id| s.store.deleted_hs_decks.contains(id)) {
            if !queued {
                continue;
            }
            s.store.deleted_hs_decks.retain(|&d| d != hs_id);
        }
        // HDT's "update decks": with it off, a deck already here keeps its list.
        let known = logged.deck_id.is_some_and(|hs| s.store.decks.iter().any(|d| d.hs_deck_id == Some(hs)));
        if known && !queued && !s.settings.auto_update_decks {
            continue;
        }
        match deckstring::decode(&logged.code) {
            Ok(deck) => {
                let id = s.import_deck(logged.name, logged.code, &deck, logged.deck_id, "hearthstone");
                if queued && s.settings.auto_select_deck {
                    s.use_deck(id);
                }
                changed = true;
            }
            Err(e) => s.notes.push(format!("Couldn't read a deck Hearthstone logged: {e}")),
        }
    }
    changed
}

fn poll_scene(sess: &mut Session, shared: &SharedState) -> bool {
    let scene = sess.loading.poll().iter().filter_map(|l| logs::scene_change(l).map(str::to_string)).last();
    match scene {
        Some(scene) => {
            shared.lock().unwrap().scene = scene;
            true
        }
        None => false,
    }
}

fn poll_power(sess: &mut Session, shared: &SharedState) -> bool {
    let lines = sess.power.poll();
    if lines.is_empty() {
        return false;
    }
    let live = sess.caught_up;
    // Parse outside the lock; catching up on a long log can take a moment. The game's
    // own lines drive everything; the on-screen copies (PowerTaskList) only say where
    // cards are shown, for the hand markers.
    let parsed: Vec<_> = lines
        .into_iter()
        .filter_map(|l| {
            if let Some(event) = power::parse_line(&l) {
                return Some((power::line_time(&l), event, Some(l)));
            }
            let event = power::parse_shown_line(&l)?;
            Some((power::line_time(&l), event, None))
        })
        .collect();

    let mut s = shared.lock().unwrap();
    let s = &mut *s;
    for (time, event, line) in parsed {
        if let Some(t) = time {
            s.game.set_time(t);
        }
        let Some(line) = line else {
            s.game.apply_shown(event);
            continue;
        };
        if matches!(event, power::PowerEvent::CreateGame) {
            sess.game_lines.clear();
        }
        sess.game_lines.push(line);
        let was_complete = s.game.complete;
        let whose_turn = s.game.current_player;
        s.game.apply(event);

        if s.game.complete && !was_complete {
            game_over(sess, s, live);
        }
        let my_turn_started = s.game.current_player != whose_turn
            && s.game.current_player.is_some()
            && s.game.current_player == s.game.local_player;
        if live && my_turn_started && !s.game.spectating {
            if let Some(hs) = platform::find_hearthstone().filter(|w| !w.foreground) {
                match s.settings.turn_start {
                    crate::settings::HsAction::Flash => platform::flash(hs.handle),
                    crate::settings::HsAction::Popup => platform::bring_to_front(hs.handle),
                    crate::settings::HsAction::None => {}
                }
            }
        }
    }
    // Bob's Buddy: a combat that just began is played out once.
    let fresh = s.game.bg_combat.as_ref().filter(|c| s.bobs_buddy.as_ref().is_none_or(|(g, t, _)| *g != s.game.generation || *t != c.turn));
    if let Some(combat) = fresh.cloned().filter(|_| s.settings.bobs_buddy && live) {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64);
        let odds = crate::bobs_buddy::simulate(&s.db, &combat, 2000, seed);
        s.bobs_buddy = Some((s.game.generation, combat.turn, odds));
    }
    true
}

fn game_over(sess: &mut Session, s: &mut Shared, live: bool) {
    if live {
        s.opponent_deck = None;
    }
    // Someone else's game: not yours to record, and your deck wasn't in it.
    if s.game.spectating {
        return;
    }
    let game_type = s.game.game_type.clone().unwrap_or_default();
    if !s.settings.record.allows(&game_type) || (s.settings.discard_zero_turn_games && s.game.turn == 0) {
        return;
    }
    // A game that starts earlier in the day than the log folder was made is from the
    // next day (Hearthstone was started before midnight).
    let start = s.game.start_time.unwrap_or(s.game.time);
    let date = if start + 60.0 < sess.started_at { logs::add_days(sess.date, 1) } else { sess.date };
    let Some(record) = record::build(&s.game, &s.db, s.deck.as_ref(), date) else { return };
    // A game played with a deck of another class: HDT can leave it out.
    let constructed = ["GT_RANKED", "GT_CASUAL", "GT_VS_FRIEND", "GT_VS_AI"].contains(&game_type.as_str());
    let wrong_deck = constructed && s.deck.as_ref().is_some_and(|d| d.store_id.is_some()) && record.deck_id.is_none();
    if wrong_deck && s.settings.wrong_deck_games == crate::settings::WrongDeck::Discard {
        return;
    }
    let summary = result_text(&record);
    let good = record.result == GameResult::Win;
    let deck_id = record.deck_id;
    let Some(id) = s.store.add_game(record) else { return }; // already recorded on an earlier run
    // HDT's Brawl decks: a deck only ever played in Tavern Brawl is one.
    if let Some(deck_id) = deck_id.filter(|_| game_type.contains("BRAWL")) {
        let elsewhere = s.store.games.iter().any(|g| g.deck_id == Some(deck_id) && !g.game_type.contains("BRAWL"));
        if let Some(d) = s.store.deck_mut(deck_id).filter(|d| d.kind.is_empty() && !elsewhere) {
            d.kind = "brawl".into();
            if let Err(e) = s.store.save_decks() {
                s.notes.push(e);
            }
        }
    }

    if s.settings.save_replays {
        match store::save_replay(id, &sess.game_lines) {
            Ok(name) => {
                if let Some(g) = s.store.game_mut(id) {
                    g.replay = name;
                }
            }
            Err(e) => s.notes.push(format!("Couldn't save the replay: {e}")),
        }
    }
    if !live {
        sess.unsaved_games = true;
        return;
    }
    if let Err(e) = s.store.save_games() {
        s.notes.push(e);
    }
    if s.settings.result_toast {
        s.toasts.push(Toast { text: summary, good, at: Instant::now() });
    }
    if s.settings.note_after_game {
        s.note_prompt = Some(id);
    }
    // HDT's Arena reward dialog, once a run is over.
    if game_type.contains("ARENA") && s.settings.arena_reward_dialog {
        let runs = store::arena_runs(s.store.games.iter());
        let ended = runs.iter().find(|r| r.games.iter().any(|g| g.id == id)).filter(|r| r.finished()).map(|r| r.key().to_string());
        if let Some(key) = ended.filter(|k| s.store.arena_reward(k).is_none()) {
            s.arena_reward_prompt = Some(key);
        }
    }
}

fn result_text(g: &store::GameRecord) -> String {
    let outcome = match (g.result, g.placement) {
        (_, Some(p)) => format!("Finished #{p}"),
        (GameResult::Win, _) => "Victory".into(),
        (GameResult::Loss, _) => "Defeat".into(),
        (GameResult::Tie, _) => "Tie".into(),
        (GameResult::Unknown, _) => "Game over".into(),
    };
    let vs = cards::class_name(&g.opponent_class);
    if vs.is_empty() || g.placement.is_some() {
        outcome
    } else {
        format!("{outcome} vs {vs} · {} turns", g.turns)
    }
}
