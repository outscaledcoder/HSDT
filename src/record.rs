//! Turning a finished game into an entry for the game history.

use crate::cards::CardDb;
use crate::game::{Game, UNKNOWN_PLAYER};
use crate::logs::{Date, format_datetime};
use crate::store::{GameRecord, GameResult};
use crate::tracker::ActiveDeck;

/// Your board as the game ended, left to right.
fn final_board(game: &Game, local: u32) -> Vec<String> {
    let mut minions: Vec<_> = game.minions(local).collect();
    minions.sort_by_key(|e| e.int_tag("ZONE_POSITION"));
    minions.into_iter().filter_map(|e| e.card_id.clone()).filter(|id| !id.is_empty()).collect()
}

pub fn build(game: &Game, db: &CardDb, deck: Option<&ActiveDeck>, date: Date) -> Option<GameRecord> {
    let local = game.local_player?;
    let opponent = game.opponent_id();
    let class_of = |p: Option<u32>| {
        p.and_then(|p| game.hero_card(p)).and_then(|h| db.get(h)?.card_class.clone()).unwrap_or_default()
    };
    let hero_of = |p: Option<u32>| p.and_then(|p| game.hero_card(p)).unwrap_or_default().to_string();
    let name_of = |p: Option<u32>| {
        p.and_then(|p| game.player(p)?.name.clone()).filter(|n| n != UNKNOWN_PLAYER).unwrap_or_default()
    };
    let start = game.start_time.unwrap_or(game.time);
    let end = game.end_time.unwrap_or(game.time);
    let result = match game.result() {
        Some("WON") => GameResult::Win,
        Some("LOST") => GameResult::Loss,
        Some("TIED") => GameResult::Tie,
        _ => GameResult::Unknown,
    };
    let player_class = class_of(Some(local));

    // Credit the deck only if it's for the class that was actually played.
    let deck = deck.filter(|d| {
        let deck_class = db.deck_class(&d.deck);
        deck_class.is_empty() || player_class.is_empty() || deck_class == player_class
    });

    let mut opponent_cards: Vec<String> = opponent
        .map(|opp| {
            game.entities
                .values()
                .filter(|e| e.is_starting_deck_card() && e.initial_controller == Some(opp))
                .filter_map(|e| e.deck_card_id().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    opponent_cards.sort();
    // Yours seen from your deck, for HDT's "Import from last game".
    let mut player_cards: Vec<String> = game
        .entities
        .values()
        .filter(|e| e.is_starting_deck_card() && e.initial_controller == Some(local))
        .filter_map(|e| e.deck_card_id().map(str::to_string))
        .collect();
    player_cards.sort();

    let hand = if game.is_battlegrounds() { Default::default() } else { game.opening_hand(local) };

    let started = format_datetime(date, start);
    Some(GameRecord {
        key: format!("{started}.{:04}", (start.fract() * 10_000.0) as u32),
        start: started,
        duration_secs: (end - start).max(0.0) as u32,
        game_type: game.game_type.clone().unwrap_or_default(),
        format: game.format_type.clone().unwrap_or_default(),
        result,
        conceded: !game.conceded.is_empty(),
        player_name: name_of(Some(local)),
        opponent_name: name_of(opponent),
        player_class,
        opponent_class: class_of(opponent),
        player_hero: hero_of(Some(local)),
        opponent_hero: hero_of(opponent),
        went_first: game.first_player.map(|p| p == local),
        turns: game.player_turns(),
        deck_id: deck.and_then(|d| d.store_id),
        deck_name: deck.map(|d| d.name.clone()).unwrap_or_default(),
        deck_code: deck.map(|d| d.code.clone()).unwrap_or_default(),
        opponent_cards,
        player_cards: if game.is_battlegrounds() { Vec::new() } else { player_cards },
        mulligan_offered: hand.offered,
        mulligan_kept: hand.kept,
        mulligan_drawn: hand.drawn,
        bg_board: if game.is_battlegrounds() { final_board(game, local) } else { Vec::new() },
        bg_tribes: if game.is_battlegrounds() { crate::tracker::bg_lobby_tribes(game, db).unwrap_or_default() } else { Vec::new() },
        duos: game.is_battlegrounds() && game.game_type.as_deref().is_some_and(|t| t.contains("DUO")),
        placement: game
            .is_battlegrounds()
            .then(|| game.player_tag(local, "PLAYER_LEADERBOARD_PLACE"))
            .filter(|&p| p > 0)
            .map(|p| p as u32),
        source: "tracker".into(),
        ..GameRecord::default()
    })
}
