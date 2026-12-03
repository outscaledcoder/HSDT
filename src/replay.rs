//! Reading a game back from its log: `--replay <Power.log>` prints what the overlay
//! would show at the end of each game, and `play_by_play` turns a saved game log
//! into the turn-by-turn list shown in the history.

use crate::cards::CardDb;
use crate::deckstring;
use crate::game::{Event, Game};
use crate::power::{self, PowerEvent};
use crate::tracker::{self, ActiveDeck, PanelView};
use std::path::Path;

pub fn run(path: &Path, deck_code: Option<&str>) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("couldn't read {}: {e}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    eprintln!("Loading card data…");
    let db = CardDb::load("enUS", false)?;
    let deck = deck_code
        .map(|c| {
            deckstring::parse_pasted(c).map(|(name, code, deck)| ActiveDeck {
                name: name.unwrap_or_else(|| "Deck".into()),
                code,
                deck,
                store_id: None,
            })
        })
        .transpose()?;

    let mut game = Game::default();
    for line in text.lines() {
        let Some(ev) = power::parse_line(line) else { continue };
        if let Some(t) = power::line_time(line) {
            game.set_time(t);
        }
        if matches!(ev, PowerEvent::CreateGame) && game.active && !game.complete {
            print_game(&game, &db, deck.as_ref(), "abandoned");
        }
        let was_complete = game.complete;
        game.apply(ev);
        if game.complete && !was_complete {
            print_game(&game, &db, deck.as_ref(), "finished");
        }
    }
    if game.active && !game.complete {
        print_game(&game, &db, deck.as_ref(), "in progress");
    }
    Ok(())
}

fn print_game(game: &Game, db: &CardDb, deck: Option<&ActiveDeck>, state: &str) {
    let you = game.local_player.map_or_else(|| "?".to_string(), |p| p.to_string());
    let length = match (game.start_time, game.end_time) {
        (Some(a), Some(b)) => format!(", {:.0}s", b - a),
        _ => String::new(),
    };
    println!(
        "\n=== Game {} ({state}): {} {}, you are player {you}, result {}{length}",
        game.generation,
        game.game_type.as_deref().unwrap_or("?"),
        game.format_type.as_deref().unwrap_or("?"),
        game.result().unwrap_or("-"),
    );
    if let Some(local) = game.local_player {
        let hand = game.opening_hand(local);
        if !hand.offered.is_empty() {
            let names = |ids: &[String]| ids.iter().map(|id| db.name(id).to_string()).collect::<Vec<_>>().join(", ");
            println!("  opening hand: offered {} | kept {} | drawn {}", names(&hand.offered), names(&hand.kept), names(&hand.drawn));
        }
    }
    print_panel("You", &tracker::player_view(game, db, deck));
    print_panel("Opponent", &tracker::opponent_view(game, db));
    let hand = tracker::opponent_hand(game, db);
    if !hand.is_empty() {
        let cards: Vec<String> = hand.iter().map(|c| format!("T{}{:?}", c.turn, c.marks)).collect();
        println!("  opponent hand: {}", cards.join(" "));
    }
    let view = tracker::overlay(game, db, deck, None, Default::default(), None);
    for (who, st) in [("you", &view.player_status), ("opponent", &view.opponent_status)] {
        let mut parts = Vec::new();
        if let Some(m) = st.max_mana {
            parts.push(format!("max mana {m}"));
        }
        if let Some(h) = st.max_health {
            parts.push(format!("max health {h}"));
        }
        if let Some(h) = st.max_hand {
            parts.push(format!("hand limit {h}"));
        }
        parts.extend(st.effects.iter().map(|e| format!("effect {} x{}", e.name, e.count)));
        if !parts.is_empty() {
            println!("  {who}: {}", parts.join(", "));
        }
    }
    for g in tracker::secret_groups(game, db) {
        let open: Vec<&str> = g.options.iter().filter(|o| !o.ruled_out).map(|o| o.name.as_str()).collect();
        println!("  {} {} secret(s) could be: {}", g.count, g.class, open.join(", "));
    }
}

fn print_panel(label: &str, view: &PanelView) {
    println!("--- {label}: {} [{}]", view.title, view.subtitle);
    for r in &view.rows {
        let note = if r.dimmed { "  (none left)" } else { "" };
        println!("  ({:>2}) {:<32} x{}{note}", r.cost, r.name, r.count);
    }
    let sections = [
        ("on top of the deck", &view.top_rows),
        ("at the bottom of the deck", &view.bottom_rows),
        ("created", &view.created_rows),
        ("known in deck", &view.known_in_deck),
    ];
    let sideboards = view.sideboards.iter().map(|(label, rows)| (label.as_str(), rows));
    for (title, rows) in sections.into_iter().chain(sideboards) {
        if !rows.is_empty() {
            println!("  {title}:");
            for r in rows {
                println!("  ({:>2}) {:<32} x{}", r.cost, r.name, r.count);
            }
        }
    }
    if let Some(w) = &view.warning {
        println!("  ! {w}");
    }
}

/// A saved game log as readable lines: who played what, turn by turn.
pub fn play_by_play(log: &str, db: &CardDb) -> Vec<String> {
    let mut game = Game::default();
    for line in log.lines() {
        if let Some(ev) = power::parse_line(line) {
            if let Some(t) = power::line_time(line) {
                game.set_time(t);
            }
            game.apply(ev);
        }
    }
    let local = game.local_player;
    let who = |p: u32| if Some(p) == local { "You" } else { "Opponent" };
    let card = |id: u32| {
        game.entities
            .get(&id)
            .and_then(|e| e.card_id.as_deref())
            .map_or_else(|| "a hidden card".to_string(), |c| db.name(c).to_string())
    };
    let controller = |id: u32| game.entities.get(&id).and_then(|e| e.controller()).unwrap_or(0);

    let mut out = Vec::new();
    let mut turn_seen = None;
    for event in &game.events {
        let (turn, player) = match event {
            Event::Played { turn, player, .. } => (*turn, *player),
            Event::Attack { turn, attacker, .. } => (*turn, controller(*attacker)),
            Event::Moved { .. } => continue,
        };
        if turn_seen != Some(turn) {
            turn_seen = Some(turn);
            out.push(format!("Turn {} · {}", turn.div_ceil(2), who(player)));
        }
        out.push(match event {
            Event::Played { entity, target: Some(t), .. } => format!("    played {} → {}", card(*entity), card(*t)),
            Event::Played { entity, .. } => format!("    played {}", card(*entity)),
            Event::Attack { attacker, defender, .. } => format!("    {} attacked {}", card(*attacker), card(*defender)),
            Event::Moved { .. } => continue,
        });
    }
    match game.result() {
        Some(r) => out.push(format!("Result: {}", r.to_lowercase())),
        None if out.is_empty() => out.push("Nothing was played.".into()),
        None => {}
    }
    out
}
