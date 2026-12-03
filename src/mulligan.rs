//! A mulligan guide from your own games. HDT's shows HSReplay.net's statistics; this one
//! counts the games you played with the deck: for each card, how often you kept it and
//! how often you won with it in your opening hand.

use crate::game::{Game, OpeningHand};
use crate::power;
use crate::store::{GameRecord, GameResult};
use std::collections::HashMap;

/// When ranking, each card's record gets this many extra games at the deck's own win
/// rate, so a card seen in one lucky game doesn't go straight to the top.
const PRIOR_GAMES: f64 = 4.0;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CardStats {
    /// Copies the mulligan offered you, and how many of them you kept.
    pub offered: u32,
    pub kept: u32,
    /// Games with the card in your hand once the mulligan was done (kept, or drawn in
    /// place of another), and how many of them you won.
    pub games: u32,
    pub wins: u32,
}

impl CardStats {
    pub fn keep_rate(&self) -> Option<f64> {
        (self.offered > 0).then(|| f64::from(self.kept) / f64::from(self.offered))
    }

    pub fn win_rate(&self) -> Option<f64> {
        (self.games > 0).then(|| f64::from(self.wins) / f64::from(self.games))
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Guide {
    /// Games counted (won or lost, with the opening hand seen), and how many were won.
    pub games: u32,
    pub wins: u32,
    pub cards: HashMap<String, CardStats>,
}

impl Guide {
    pub fn from_games<'a>(games: impl IntoIterator<Item = &'a GameRecord>) -> Guide {
        let mut guide = Guide::default();
        for g in games {
            let won = match g.result {
                GameResult::Win => true,
                GameResult::Loss => false,
                _ => continue,
            };
            if g.mulligan_offered.is_empty() {
                continue;
            }
            guide.games += 1;
            guide.wins += u32::from(won);
            for card in &g.mulligan_offered {
                guide.cards.entry(card.clone()).or_default().offered += 1;
            }
            for card in &g.mulligan_kept {
                guide.cards.entry(card.clone()).or_default().kept += 1;
            }
            let mut hand: Vec<&String> = g.mulligan_kept.iter().chain(&g.mulligan_drawn).collect();
            hand.sort();
            hand.dedup();
            for card in hand {
                let c = guide.cards.entry(card.clone()).or_default();
                c.games += 1;
                c.wins += u32::from(won);
            }
        }
        guide
    }

    pub fn win_rate(&self) -> Option<f64> {
        (self.games > 0).then(|| f64::from(self.wins) / f64::from(self.games))
    }

    /// The cards that have been in an opening hand, best first: ranked by their win rate
    /// there, pulled towards the deck's own while they've been seen in few games.
    pub fn ranked(&self) -> Vec<&str> {
        let base = self.win_rate().unwrap_or(0.5);
        let score = |c: &CardStats| (f64::from(c.wins) + base * PRIOR_GAMES) / (f64::from(c.games) + PRIOR_GAMES);
        let mut cards: Vec<(&str, &CardStats)> = self.cards.iter().filter(|(_, c)| c.games > 0).map(|(id, c)| (id.as_str(), c)).collect();
        cards.sort_by(|a, b| score(b.1).total_cmp(&score(a.1)).then(b.1.games.cmp(&a.1.games)).then(a.0.cmp(b.0)));
        cards.into_iter().map(|(id, _)| id).collect()
    }
}

/// Your games with a deck, for its guide.
pub fn deck_games(games: &[GameRecord], deck_id: u64) -> impl Iterator<Item = &GameRecord> {
    games.iter().filter(move |g| g.deck_id == Some(deck_id))
}

/// Your opening hand in a saved game log, if the deal is in it.
pub fn from_log(log: &str) -> Option<OpeningHand> {
    let mut game = Game::default();
    for line in log.lines() {
        if let Some(ev) = power::parse_line(line) {
            game.apply(ev);
        }
    }
    let hand = game.opening_hand(game.local_player?);
    (!hand.offered.is_empty()).then_some(hand)
}

/// The games recorded before the tracker kept opening hands, with a saved log to read
/// theirs from: (game ID, log file).
pub fn missing(games: &[GameRecord]) -> Vec<(u64, String)> {
    games
        .iter()
        .filter(|g| g.mulligan_offered.is_empty() && !g.replay.is_empty() && !g.is_battlegrounds())
        .map(|g| (g.id, g.replay.clone()))
        .collect()
}

pub fn set_hand(game: &mut GameRecord, hand: OpeningHand) {
    game.mulligan_offered = hand.offered;
    game.mulligan_kept = hand.kept;
    game.mulligan_drawn = hand.drawn;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(result: GameResult, offered: &[&str], kept: &[&str], drawn: &[&str]) -> GameRecord {
        let v = |cards: &[&str]| cards.iter().map(|c| c.to_string()).collect();
        GameRecord { result, mulligan_offered: v(offered), mulligan_kept: v(kept), mulligan_drawn: v(drawn), ..GameRecord::default() }
    }

    #[test]
    fn counts_keeps_and_opening_hand_wins() {
        use GameResult::*;
        let games = [
            game(Win, &["A", "B", "C"], &["A", "B"], &["D"]),
            game(Loss, &["A", "A", "C"], &["A"], &["C", "E"]),
            game(Win, &["B", "C", "D", "E"], &["B", "C", "D", "E"], &[]),
            // Not counted: no result, or the opening hand wasn't seen.
            game(Tie, &["A", "B", "C"], &["A"], &[]),
            game(Win, &[], &[], &[]),
        ];
        let g = Guide::from_games(&games);
        assert_eq!((g.games, g.wins), (3, 2));
        // Offered three times (twice in one game), kept twice; in hand in two games.
        assert_eq!(g.cards["A"], CardStats { offered: 3, kept: 2, games: 2, wins: 1 });
        // Sent back in the second game, then drawn again: still in that opening hand.
        assert_eq!(g.cards["C"], CardStats { offered: 3, kept: 1, games: 2, wins: 1 });
        // Only ever drawn in the mulligan the first time.
        assert_eq!(g.cards["D"], CardStats { offered: 1, kept: 1, games: 2, wins: 2 });
        assert_eq!(g.cards["C"].keep_rate(), Some(1.0 / 3.0));
        assert_eq!(g.cards["D"].win_rate(), Some(1.0));
        assert_eq!(g.ranked()[0], "B", "2 of 2, ahead of D's 2 of 2 by name; A and C won 1 of 2");
        assert_eq!(g.ranked().len(), 5);
    }

    #[test]
    fn one_lucky_game_doesnt_top_the_list() {
        use GameResult::*;
        let mut games = vec![game(Win, &["X"], &["X"], &[])];
        for i in 0..10 {
            games.push(game(if i < 8 { Win } else { Loss }, &["Y", "W"], &["Y"], &[]));
        }
        for _ in 0..6 {
            games.push(game(Loss, &["Z"], &["Z"], &[]));
        }
        let g = Guide::from_games(&games);
        // X won 1 of 1 and Y 8 of 10, with the deck at 9 of 17: Y's record says more.
        // W was always sent back, so it has no opening-hand record to rank.
        assert_eq!(g.ranked(), ["Y", "X", "Z"]);
        assert_eq!(g.cards["W"].keep_rate(), Some(0.0));
    }
}
