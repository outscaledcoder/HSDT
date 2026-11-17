//! `--replay <Power.log>`: runs a log through the tracker and prints what the
//! overlay would show at the end of each game. Handy for checking the parser.

use crate::cards::CardDb;
use crate::deckstring;
use crate::game::Game;
use crate::power::{self, PowerEvent};
use crate::tracker::{self, ActiveDeck, PanelView};
use std::path::Path;

pub fn run(path: &Path, deck_code: Option<&str>) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("couldn't read {}: {e}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    eprintln!("Loading card data…");
    let db = CardDb::load(false)?;
    let deck = deck_code
        .map(|c| {
            deckstring::parse_pasted(c).map(|(name, code, deck)| ActiveDeck {
                name: name.unwrap_or_else(|| "Deck".into()),
                code,
                deck,
            })
        })
        .transpose()?;

    let mut game = Game::default();
    for line in text.lines() {
        let Some(ev) = power::parse_line(line) else { continue };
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
    println!(
        "\n=== Game {} ({state}): {} {}, you are player {you}, result {}",
        game.generation,
        game.game_type.as_deref().unwrap_or("?"),
        game.format_type.as_deref().unwrap_or("?"),
        game.result().unwrap_or("-"),
    );
    print_panel("You", &tracker::player_view(game, db, deck));
    print_panel("Opponent", &tracker::opponent_view(game, db));
}

fn print_panel(label: &str, view: &PanelView) {
    println!("--- {label}: {} [{}]", view.title, view.subtitle);
    for r in &view.rows {
        let note = if r.dimmed { "  (none left)" } else { "" };
        println!("  ({:>2}) {:<32} x{}{note}", r.cost, r.name, r.count);
    }
    if !view.created_rows.is_empty() {
        println!("  created:");
        for r in &view.created_rows {
            println!("  ({:>2}) {:<32} x{}", r.cost, r.name, r.count);
        }
    }
    if let Some(w) = &view.warning {
        println!("  ! {w}");
    }
}
