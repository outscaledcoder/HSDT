//! What the two overlay panels show, derived from the game state and the deck list.

use crate::cards::CardDb;
use crate::deckstring::DeckCode;
use crate::game::{Entity, Game};
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct ActiveDeck {
    pub name: String,
    /// The deck code, kept so the deck survives a restart.
    pub code: String,
    pub deck: DeckCode,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub card_id: String,
    pub name: String,
    pub cost: i32,
    pub legendary: bool,
    pub count: u32,
    /// None left in the deck: drawn greyed out.
    pub dimmed: bool,
    /// Chance that the next draw is this card.
    pub draw_chance: Option<f32>,
    /// Cards the game hasn't shown us, e.g. shuffled into your deck face down.
    pub unknown: bool,
}

#[derive(Debug, Clone, Default)]
pub struct PanelView {
    pub title: String,
    pub subtitle: String,
    pub rows: Vec<Row>,
    /// Cards that weren't in the original deck (shuffled in, generated, given).
    pub created_rows: Vec<Row>,
    pub warning: Option<String>,
}

/// Your deck: what's left in it, live.
pub fn player_view(game: &Game, db: &CardDb, deck: Option<&ActiveDeck>) -> PanelView {
    let mut view = PanelView {
        title: deck.map_or_else(|| "No deck list".to_string(), |d| d.name.clone()),
        ..PanelView::default()
    };
    if game.active && game.is_unsupported_mode() {
        view.subtitle = "This game mode isn't tracked".into();
        return view;
    }
    let local = game.local_player.filter(|_| game.active);

    // Starting-deck cards that have left the deck, and cards added to the deck mid-game:
    // by card when we know it, otherwise by the card that put it there.
    let mut drawn: HashMap<&str, u32> = HashMap::new();
    let mut added: HashMap<&str, u32> = HashMap::new();
    let mut hidden: HashMap<Option<String>, u32> = HashMap::new();
    let mut originals_in_deck = 0;
    let mut deck_left = None;
    if let Some(pid) = local {
        for e in game.entities.values() {
            if e.is_starting_deck_card() && e.initial_controller == Some(pid) {
                if e.zone() == "DECK" {
                    originals_in_deck += 1;
                } else if let Some(id) = e.deck_card_id() {
                    *drawn.entry(id).or_default() += 1;
                }
            } else if e.controller() == Some(pid) && e.zone() == "DECK" {
                match e.card_id.as_deref() {
                    Some(id) => *added.entry(id).or_default() += 1,
                    None => *hidden.entry(creator_name(game, db, e)).or_default() += 1,
                }
            }
        }
        let left = game.zone_count(pid, "DECK");
        deck_left = Some(left);
        view.subtitle = format!("Deck {left} · Hand {}", game.zone_count(pid, "HAND"));
        view.subtitle += &game_status(game, true);
    } else if game.active && !game.complete {
        view.subtitle = "Mulligan…".into();
    }

    let chance = |n: u32| deck_left.filter(|&l| l > 0).map(|l| n as f32 / l as f32);

    match deck {
        Some(d) => {
            if local.is_none() {
                view.subtitle = format!("{} cards", d.deck.total_cards());
            }
            let mut unmatched = drawn.clone();
            let mut stray = 0;
            for &(dbf, copies) in &d.deck.cards {
                let Some(card) = db.by_dbf(dbf) else {
                    view.rows.push(Row {
                        card_id: String::new(),
                        name: format!("Card #{dbf}"),
                        cost: 0,
                        legendary: false,
                        count: copies,
                        dimmed: false,
                        draw_chance: None,
                        unknown: false,
                    });
                    continue;
                };
                let used = unmatched.remove(card.id.as_str()).unwrap_or(0);
                stray += used.saturating_sub(copies);
                let left = copies.saturating_sub(used);
                let mut row = make_row(db, &card.id, left);
                row.draw_chance = chance(left).filter(|_| left > 0);
                view.rows.push(row);
            }
            stray += unmatched.values().sum::<u32>();
            if stray >= 2 {
                view.warning = Some(format!(
                    "{stray} cards you drew aren't in this list. Wrong deck selected?"
                ));
            }
            // Original cards can leave the deck without being shown (replaced face down,
            // removed). We know how many originals are really still in there, just not
            // which ones, so the list can claim more than that.
            let listed: u32 = view.rows.iter().map(|r| r.count).sum();
            if local.is_some() && listed > originals_in_deck {
                let gone = listed - originals_in_deck;
                if originals_in_deck == 0 {
                    for row in &mut view.rows {
                        row.count = 0;
                        row.dimmed = true;
                        row.draw_chance = None;
                    }
                } else {
                    let scale = originals_in_deck as f32 / listed as f32;
                    for row in &mut view.rows {
                        row.draw_chance = row.draw_chance.map(|c| c * scale);
                    }
                }
                let what = if gone == 1 { "1 card was".to_string() } else { format!("{gone} cards were") };
                let tail = if originals_in_deck > 0 { " The counts above may be too high." } else { "" };
                view.warning.get_or_insert(format!("{what} replaced or removed from your deck face down.{tail}"));
            }
        }
        // Without a list we can still show what you've drawn so far.
        None => {
            view.rows = drawn.iter().map(|(id, &n)| make_row(db, id, n)).collect();
            if local.is_none() {
                view.subtitle = "Queue a game, or paste a deck code via ⚙".into();
            }
        }
    }
    view.created_rows = added
        .iter()
        .map(|(id, &n)| {
            let mut row = make_row(db, id, n);
            row.draw_chance = chance(n);
            row
        })
        .collect();
    for (creator, n) in hidden {
        view.created_rows.push(Row {
            card_id: String::new(),
            // "Deathwing, Worldbreaker" -> "Deathwing": rows are narrow.
            name: creator.map_or_else(
                || "Unknown card".to_string(),
                |c| format!("Unknown · {}", c.split(',').next().unwrap_or(&c)),
            ),
            cost: 0,
            legendary: false,
            count: n,
            dimmed: false,
            draw_chance: chance(n),
            unknown: true,
        });
    }
    sort(&mut view.rows);
    sort(&mut view.created_rows);
    view
}

/// Name of the card that created `e` (shown on hidden cards so you know where they came from).
fn creator_name(game: &Game, db: &CardDb, e: &Entity) -> Option<String> {
    let creator: u32 = e.tag("DISPLAYED_CREATOR").or_else(|| e.tag("CREATOR"))?.parse().ok()?;
    let card_id = game.entities.get(&creator)?.card_id.as_deref()?;
    Some(db.get(card_id).map_or_else(|| card_id.to_string(), |c| c.name.clone()))
}

/// The opponent: which of their deck cards they've shown, and what they've played that they generated.
pub fn opponent_view(game: &Game, db: &CardDb) -> PanelView {
    let mut view = PanelView { title: "Opponent".into(), ..PanelView::default() };
    if !game.active {
        view.subtitle = "Waiting for a game".into();
        return view;
    }
    if game.is_unsupported_mode() {
        view.subtitle = "This game mode isn't tracked".into();
        return view;
    }
    let Some(opp) = game.opponent_id() else {
        view.subtitle = "Mulligan…".into();
        return view;
    };
    if let Some(p) = game.player(opp).filter(|p| p.name_known()) {
        let name = p.name.as_deref().unwrap_or_default();
        view.title = name.split('#').next().unwrap_or(name).to_string();
    }
    if let Some(class) = game.hero_card(opp).and_then(|c| db.get(c)?.card_class.as_deref()) {
        view.title += &format!(" · {}", class_name(class));
    }
    view.subtitle = format!(
        "Hand {} · Deck {}{}",
        game.zone_count(opp, "HAND"),
        game.zone_count(opp, "DECK"),
        game_status(game, false)
    );

    let mut from_deck: HashMap<&str, u32> = HashMap::new();
    let mut created: HashMap<&str, u32> = HashMap::new();
    for e in game.entities.values() {
        if e.is_starting_deck_card() && e.initial_controller == Some(opp) {
            if let Some(id) = e.deck_card_id() {
                *from_deck.entry(id).or_default() += 1;
            }
        } else if e.controller() == Some(opp)
            && e.was_in_hand
            && !matches!(e.card_type(), "ENCHANTMENT" | "HERO_POWER")
        {
            if let Some(id) = e.card_id.as_deref() {
                *created.entry(id).or_default() += 1;
            }
        }
    }
    view.rows = from_deck.iter().map(|(id, &n)| make_row(db, id, n)).collect();
    view.created_rows = created.iter().map(|(id, &n)| make_row(db, id, n)).collect();
    sort(&mut view.rows);
    sort(&mut view.created_rows);
    view
}

/// Turn number while playing; the local player's result once it's over.
fn game_status(game: &Game, with_result: bool) -> String {
    match game.result() {
        Some("WON") if with_result => " · Won".into(),
        Some("LOST") if with_result => " · Lost".into(),
        Some(_) if with_result => " · Tied".into(),
        Some(_) => " · Game over".into(),
        None if game.turn > 0 => format!(" · Turn {}", game.turn.div_ceil(2)),
        None => String::new(),
    }
}

fn make_row(db: &CardDb, card_id: &str, count: u32) -> Row {
    let card = db.get(card_id);
    Row {
        card_id: card_id.to_string(),
        name: card.map_or_else(|| card_id.to_string(), |c| c.name.clone()),
        cost: card.map_or(0, |c| c.cost),
        legendary: card.is_some_and(|c| c.is_legendary()),
        count,
        dimmed: count == 0,
        draw_chance: None,
        unknown: false,
    }
}

/// Sorts by cost then name (unknown cards last), and folds together rows that look
/// identical: different card IDs can share a name and cost (e.g. a generated card's variants).
fn sort(rows: &mut Vec<Row>) {
    rows.sort_by(|a, b| {
        (a.unknown, a.cost, &a.name).cmp(&(b.unknown, b.cost, &b.name))
    });
    rows.dedup_by(|later, kept| {
        let same = later.name == kept.name && later.cost == kept.cost && later.unknown == kept.unknown;
        if same {
            kept.count += later.count;
            kept.dimmed = kept.count == 0;
            kept.draw_chance = match (kept.draw_chance, later.draw_chance) {
                (Some(a), Some(b)) => Some(a + b),
                (a, b) => a.or(b),
            };
        }
        same
    });
}

fn class_name(class: &str) -> String {
    match class {
        "DEATHKNIGHT" => "Death Knight".into(),
        "DEMONHUNTER" => "Demon Hunter".into(),
        other => {
            let lower = other.to_lowercase();
            let mut chars = lower.chars();
            chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::power::parse_line;

    fn game_from(lines: &[&str]) -> Game {
        let mut game = Game::default();
        for l in lines {
            if let Some(ev) = parse_line(&format!("D 00:00:00.0 GameState.DebugPrintPower() - {l}")) {
                game.apply(ev);
            }
        }
        game
    }

    /// Deathwing, Worldbreaker's "Enthrall" shuffles cards into your deck face down:
    /// the log creates them with no card ID. They must still be listed, or the rows
    /// don't add up to the deck count.
    #[test]
    fn lists_face_down_cards_shuffled_into_your_deck() {
        let game = game_from(&[
            "CREATE_GAME",
            "    GameEntity EntityID=1",
            "    Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=1]",
            "    Player EntityID=3 PlayerID=2 GameAccountId=[hi=1 lo=2]",
            "    FULL_ENTITY - Creating ID=4 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=1",
            "    FULL_ENTITY - Creating ID=5 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=1",
            "BLOCK_START BlockType=TRIGGER Entity=GameEntity",
            "    SHOW_ENTITY - Updating Entity=4 CardID=CATA_190h",
            "        tag=ZONE value=HAND",
            "BLOCK_END",
            "BLOCK_START BlockType=POWER Entity=4",
            "    FULL_ENTITY - Creating ID=9 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=1",
            "    TAG_CHANGE Entity=9 tag=DISPLAYED_CREATOR value=4",
            "    FULL_ENTITY - Creating ID=10 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=1",
            "    TAG_CHANGE Entity=10 tag=DISPLAYED_CREATOR value=4",
            "BLOCK_END",
        ]);
        assert_eq!(game.local_player, Some(1));
        let view = player_view(&game, &CardDb::default(), None);
        assert!(view.subtitle.starts_with("Deck 3 "), "{}", view.subtitle);
        let unknown: Vec<_> = view.created_rows.iter().filter(|r| r.unknown).collect();
        assert_eq!(unknown.len(), 1);
        assert_eq!(unknown[0].count, 2);
        // With no card data loaded the creator falls back to its card ID.
        assert_eq!(unknown[0].name, "Unknown · CATA_190h");
        assert_eq!(unknown[0].draw_chance, Some(2.0 / 3.0));
    }
}

#[cfg(test)]
mod replaced_tests {
    use super::*;
    use crate::power::parse_line;

    /// The Fires of Zin-Azshari ("Replace your deck with minions...") swaps the cards
    /// still in your deck for hidden ones. The log only shows a creator tag landing on
    /// each deck card. The list must stop claiming those originals are still there.
    #[test]
    fn deck_replaced_face_down_greys_out_the_list() {
        let db = CardDb::from_json(
            br#"[{"id":"A","dbfId":1,"name":"Alpha","cost":1},
                 {"id":"B","dbfId":2,"name":"Beta","cost":2},
                 {"id":"F","dbfId":3,"name":"Fires","cost":3}]"#,
        )
        .unwrap();
        let mut game = Game::default();
        for l in [
            "CREATE_GAME",
            "    GameEntity EntityID=1",
            "    Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=1]",
            "    Player EntityID=3 PlayerID=2 GameAccountId=[hi=1 lo=2]",
            "    FULL_ENTITY - Creating ID=4 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=1",
            "    FULL_ENTITY - Creating ID=5 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=1",
            "BLOCK_START BlockType=TRIGGER Entity=GameEntity",
            "    SHOW_ENTITY - Updating Entity=4 CardID=A",
            "        tag=ZONE value=HAND",
            "BLOCK_END",
            "BLOCK_START BlockType=POWER Entity=4",
            "    FULL_ENTITY - Creating ID=9 CardID=F",
            "        tag=ZONE value=PLAY",
            "        tag=CONTROLLER value=1",
            "        tag=CREATOR value=4",
            "    TAG_CHANGE Entity=5 tag=DISPLAYED_CREATOR value=9",
            "BLOCK_END",
        ] {
            if let Some(ev) = parse_line(&format!("D 00:00:00.0 GameState.DebugPrintPower() - {l}")) {
                game.apply(ev);
            }
        }
        let deck = ActiveDeck {
            name: "Test".into(),
            code: String::new(),
            deck: DeckCode { format: 1, heroes: vec![7], cards: vec![(1, 1), (2, 1)], sideboards: vec![] },
        };
        let view = player_view(&game, &db, Some(&deck));
        assert!(view.subtitle.starts_with("Deck 1 "), "{}", view.subtitle);
        assert!(view.rows.iter().all(|r| r.count == 0 && r.dimmed), "{:?}", view.rows);
        let unknown: Vec<_> = view.created_rows.iter().filter(|r| r.unknown).collect();
        assert_eq!(unknown.len(), 1);
        assert_eq!(unknown[0].name, "Unknown · Fires");
        assert_eq!(view.warning.as_deref(), Some("1 card was replaced or removed from your deck face down."));
    }
}
