//! What the overlay shows, worked out from the game state, the deck list and the
//! card database.

use crate::cards::{CardDb, Rarity};
use crate::counters::{Counter, counters};
use crate::deckstring::DeckCode;
use crate::game::{Entity, Game};
use crate::secrets::trigger_of;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct ActiveDeck {
    pub name: String,
    pub code: String,
    pub deck: DeckCode,
    /// The deck's id in the store, when it's saved there.
    pub store_id: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub card_id: String,
    pub name: String,
    pub cost: i32,
    pub rarity: Rarity,
    pub count: u32,
    /// None left in the deck: drawn greyed out.
    pub dimmed: bool,
    /// Chance that the next draw is this card.
    pub draw_chance: Option<f32>,
    /// Cards the game hasn't shown us, e.g. shuffled into your deck face down.
    pub unknown: bool,
    /// Copies of this card in your hand right now.
    pub in_hand: u32,
    /// The card you drew most recently.
    pub last_drawn: bool,
    /// Copies of this card you discarded.
    pub discarded: u32,
    /// Not in the original deck (shuffled in, generated, given): HDT marks these
    /// with a gift icon.
    pub created: bool,
}

#[derive(Debug, Clone, Default)]
pub struct PanelView {
    pub title: String,
    pub subtitle: String,
    /// Cards in hand and in the deck, during a game.
    pub counts: Option<(usize, usize)>,
    /// "Turn 3", "Won", ... during or after a game.
    pub status: String,
    pub rows: Vec<Row>,
    /// Cards that weren't in the original deck (shuffled in, generated, given).
    pub created_rows: Vec<Row>,
    /// Opponent: cards we know are in their deck (e.g. shuffled in where we saw them).
    pub known_in_deck: Vec<Row>,
    /// Cards known to be on top of the deck (next draw first) and at the bottom.
    pub top_rows: Vec<Row>,
    pub bottom_rows: Vec<Row>,
    /// Cards that come with a card in the deck (E.T.C.'s band, Zilliax's modules),
    /// headed by that card.
    pub sideboards: Vec<(String, Vec<Row>)>,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct ViewOptions {
    /// Leave drawn cards out of your deck list instead of greying them.
    pub remove_drawn: bool,
    pub opponent_created: bool,
    pub opponent_known_in_deck: bool,
    pub deck_positions: bool,
    pub sideboards: bool,
}

impl Default for ViewOptions {
    fn default() -> Self {
        ViewOptions {
            remove_drawn: false,
            opponent_created: true,
            opponent_known_in_deck: true,
            deck_positions: true,
            sideboards: true,
        }
    }
}

/// A card in the opponent's hand.
#[derive(Debug, Clone, PartialEq)]
pub struct HandCard {
    /// The card's entity in the game (its markers follow it as the hand moves).
    pub entity: u32,
    /// The opponent's turn number it arrived on (0 = starting hand).
    pub turn: u32,
    pub marks: Vec<Mark>,
    /// What it is, when that's public (a returned card, one we gave them).
    pub card_id: Option<String>,
    /// The card to picture on its marker, as HDT does: the card itself when known,
    /// otherwise the card that created it.
    pub source: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    Coin,
    /// Drawn in place of a card sent back in the mulligan.
    Mulligan,
    /// In their opening hand and kept through the mulligan.
    Kept,
    /// Drawn from their deck by a card's effect (its name).
    DrawnBy(String),
    /// Forged while in their hand.
    Forged,
    /// Bounced back from the board or graveyard.
    Returned,
    /// Made by another card (its name).
    Created(String),
    /// Taken from us.
    Stolen,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SecretOption {
    pub card_id: String,
    pub name: String,
    pub ruled_out: bool,
}

/// The enemy's face-down secrets of one class and what they can still be.
#[derive(Debug, Clone, PartialEq)]
pub struct SecretGroup {
    pub class: String,
    pub count: usize,
    pub options: Vec<SecretOption>,
}

/// Numbers shown next to a hero.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    pub counters: Vec<Counter>,
    /// Damage the board could deal.
    pub attack: i64,
    /// Fatigue damage of the next draw, once the deck is empty.
    pub fatigue: Option<i64>,
    /// Limits that a card has moved off their usual value: max mana (10), the
    /// hero's max health (30) and hand size (10).
    pub max_mana: Option<i64>,
    pub max_health: Option<i64>,
    pub max_hand: Option<i64>,
    /// Ongoing effects on the player or their hero ("costs (3) less", extra attack...).
    pub effects: Vec<Effect>,
}

/// An enchantment on a player or their hero: the game's own record of an ongoing
/// effect, so every card's effects show up without a list of them.
#[derive(Debug, Clone, PartialEq)]
pub struct Effect {
    pub name: String,
    /// The card that caused it, when known (shown on hover).
    pub source: Option<String>,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Timers {
    /// Seconds into the current turn.
    pub turn: f64,
    pub yours: f64,
    pub theirs: f64,
    pub your_turn: bool,
}

/// Everything the overlay draws for one frame.
/// The order the cards on both boards came into play, ranked together as HDT ranks
/// them (1 = the earliest still there). Minions left to right as shown on screen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BoardOrder {
    pub player: Vec<u32>,
    pub opponent: Vec<u32>,
    pub player_weapon: Option<u32>,
    pub opponent_weapon: Option<u32>,
}

pub fn board_order(game: &Game) -> BoardOrder {
    let (Some(you), Some(them)) = (game.local_player, game.opponent_id()) else { return BoardOrder::default() };
    let (your_board, their_board) = (game.shown_board(you), game.shown_board(them));
    let (your_weapon, their_weapon) = (game.shown_weapon(you), game.shown_weapon(them));
    let mut all: Vec<(u64, u32)> = your_board
        .iter()
        .chain(&their_board)
        .chain(your_weapon.iter())
        .chain(their_weapon.iter())
        .filter_map(|(id, e)| Some((e.board_order?, *id)))
        .collect();
    all.sort();
    let rank = |id: u32| all.iter().position(|(_, x)| *x == id).map_or(0, |i| i as u32 + 1);
    BoardOrder {
        player: your_board.iter().map(|(id, _)| rank(*id)).collect(),
        opponent: their_board.iter().map(|(id, _)| rank(*id)).collect(),
        player_weapon: your_weapon.map(|(id, _)| rank(id)),
        opponent_weapon: their_weapon.map(|(id, _)| rank(id)),
    }
}

/// A Battlegrounds player on the leaderboard.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BgPlayer {
    pub place: i64,
    pub hero: String,
    pub name: String,
    pub tier: i64,
    pub you: bool,
    /// Their board when you last fought them, and how many turns ago that was.
    pub board: Option<(crate::game::BgBoard, u32)>,
}

pub fn bg_players(game: &Game, db: &CardDb) -> Vec<BgPlayer> {
    if !game.is_battlegrounds() {
        return Vec::new();
    }
    game.bg_leaderboard()
        .into_iter()
        .map(|(place, hero, e)| BgPlayer {
            place,
            name: db.name(&hero).to_string(),
            tier: e.int_tag("PLAYER_TECH_LEVEL"),
            you: e.controller().is_some() && e.controller() == game.local_player,
            board: game.bg_boards.get(&hero).map(|b| (b.clone(), game.player_turns().saturating_sub(b.turn.div_ceil(2)))),
            hero,
        })
        .collect()
}

#[derive(Debug, Clone, Default)]
pub struct Overlay {
    /// A game is being played right now.
    pub in_game: bool,
    /// A game is being played or has just ended (still on its screen).
    pub active: bool,
    pub battlegrounds: bool,
    /// Battlegrounds Duos (its own minions join the pool).
    pub bg_duos: bool,
    /// The tribes in this Battlegrounds lobby, once the minions seen show them.
    pub bg_tribes: Option<Vec<String>>,
    /// The mulligan is over and the first turn has begun.
    pub play_started: bool,
    pub player: PanelView,
    pub opponent: PanelView,
    /// The opponent's hand, left to right as it shows on screen.
    pub opponent_hand: Vec<HandCard>,
    /// During the mulligan, your hand left to right as it shows (not The Coin), by card
    /// ID: the cards offered while you choose, then the hand you'll start with.
    pub mulligan: Vec<String>,
    /// HDT's board entry order: the order each minion and weapon came into play.
    pub board_order: BoardOrder,
    /// Battlegrounds: the leaderboard, with each opponent's board when last fought.
    pub bg_players: Vec<BgPlayer>,
    pub secrets: Vec<SecretGroup>,
    pub player_status: Status,
    pub opponent_status: Status,
    pub timers: Option<Timers>,
    pub bg_tier: i64,
    /// The highest tavern tier in this lobby (0 when not known).
    pub bg_max_tier: i64,
    pub bg_turn: u32,
}

/// `now`: local time of day in seconds, for the turn timers. `opponent_deck`: a list
/// the user linked for the opponent, to track what's left of it.
pub fn overlay(
    game: &Game,
    db: &CardDb,
    deck: Option<&ActiveDeck>,
    opponent_deck: Option<&DeckCode>,
    opts: ViewOptions,
    now: Option<f64>,
) -> Overlay {
    let in_game = game.active && !game.complete;
    let mut out = Overlay {
        in_game,
        active: game.active,
        battlegrounds: game.is_battlegrounds(),
        bg_duos: game.is_battlegrounds() && game.game_type.as_deref().is_some_and(|t| t.contains("DUO")),
        play_started: game.play_started,
        player: player_view_with(game, db, deck, opts),
        opponent: opponent_view_with(game, db, opponent_deck, opts),
        ..Overlay::default()
    };
    let (Some(local), Some(opp)) = (game.local_player, game.opponent_id()) else { return out };
    if !game.active {
        return out;
    }
    out.opponent_hand = opponent_hand(game, db);
    if in_game && game.in_mulligan() && !game.is_battlegrounds() {
        out.mulligan = mulligan_hand(game, local);
    }
    out.board_order = board_order(game);
    out.bg_players = bg_players(game, db);
    out.secrets = secret_groups(game, db);

    let mut ours: Vec<&str> = deck
        .map(|d| d.deck.cards.iter().filter_map(|&(dbf, _)| db.by_dbf(dbf).map(|c| c.id.as_str())).collect())
        .unwrap_or_default();
    ours.extend(known_cards(game, local));
    out.player_status = status(game, db, local, &ours);
    out.opponent_status = status(game, db, opp, &known_cards(game, opp));
    if in_game {
        out.timers = timers(game, now);
    }
    out.bg_tier = game.player_tag(local, "PLAYER_TECH_LEVEL");
    out.bg_tribes = if game.is_battlegrounds() { bg_lobby_tribes(game, db) } else { None };
    // Every hero carries the lobby's highest tier.
    out.bg_max_tier = game.entities.values().filter(|e| e.card_type() == "HERO").map(|e| e.int_tag("BACON_MAX_PLAYER_TECH_LEVEL")).max().unwrap_or(0);
    out.bg_turn = game.player_turns();
    out
}

/// See [`Overlay::mulligan`].
fn mulligan_hand(game: &Game, local: u32) -> Vec<String> {
    let mut hand: Vec<_> = game.entities.values().filter(|e| e.controller() == Some(local) && e.zone() == "HAND" && !e.is_coin()).collect();
    hand.sort_by_key(|e| e.int_tag("ZONE_POSITION"));
    hand.into_iter().map(|e| e.card_id.clone().unwrap_or_default()).collect()
}

/// Your deck: what's left in it, live.
pub fn player_view(game: &Game, db: &CardDb, deck: Option<&ActiveDeck>) -> PanelView {
    player_view_with(game, db, deck, ViewOptions::default())
}

pub fn player_view_with(game: &Game, db: &CardDb, deck: Option<&ActiveDeck>, opts: ViewOptions) -> PanelView {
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
    let mut in_hand: HashMap<&str, u32> = HashMap::new();
    let mut discarded: HashMap<&str, u32> = HashMap::new();
    let mut originals_in_deck = 0;
    let mut deck_left = None;
    let mut last_drawn = None;
    if let Some(pid) = local {
        for e in game.entities.values() {
            if e.is_starting_deck_card() && e.initial_controller == Some(pid) {
                if e.zone() == "DECK" {
                    originals_in_deck += 1;
                } else if let Some(id) = e.deck_card_id() {
                    *drawn.entry(db.canonical_id(id)).or_default() += 1;
                    if e.discarded {
                        *discarded.entry(db.canonical_id(id)).or_default() += 1;
                    }
                }
            } else if e.controller() == Some(pid) && e.zone() == "DECK" {
                match e.card_id.as_deref() {
                    Some(id) => *added.entry(id).or_default() += 1,
                    None => *hidden.entry(creator_name(game, db, e)).or_default() += 1,
                }
            }
            if e.controller() == Some(pid) && e.zone() == "HAND" {
                if let Some(id) = e.card_id.as_deref() {
                    *in_hand.entry(db.canonical_id(id)).or_default() += 1;
                }
            }
        }
        last_drawn = game
            .last_drawn
            .get(pid as usize)
            .copied()
            .flatten()
            .and_then(|id| game.entities.get(&id)?.card_id.as_deref())
            .map(|id| db.canonical_id(id));
        let left = game.zone_count(pid, "DECK");
        deck_left = Some(left);
        let hand = game.zone_count(pid, "HAND");
        view.counts = Some((hand, left));
        view.status = game_status(game, true);
        view.subtitle = format!("Deck {left} · Hand {hand}");
        if !view.status.is_empty() {
            view.subtitle += &format!(" · {}", view.status);
        }
    } else if game.active && !game.complete {
        view.subtitle = "Mulligan…".into();
    }

    let chance = |n: u32| deck_left.filter(|&l| l > 0).map(|l| n as f32 / l as f32);
    let mark = |mut row: Row| {
        let id = db.canonical_id(&row.card_id);
        row.in_hand = in_hand.get(id).copied().unwrap_or(0);
        row.discarded = discarded.get(id).copied().unwrap_or(0);
        row.last_drawn = last_drawn == Some(id);
        row
    };

    match deck {
        Some(d) => {
            if local.is_none() {
                view.subtitle = format!("{} cards", d.deck.total_cards());
            }
            let mut unmatched = drawn.clone();
            let mut stray = 0;
            for &(dbf, copies) in &d.deck.cards {
                let Some(card) = db.by_dbf(dbf) else {
                    view.rows.push(Row { name: format!("Card #{dbf}"), count: copies, ..blank_row() });
                    continue;
                };
                let used = unmatched.remove(db.canonical_id(&card.id)).unwrap_or(0);
                stray += used.saturating_sub(copies);
                let left = copies.saturating_sub(used);
                let mut row = make_row(db, &card.id, left);
                row.draw_chance = chance(left).filter(|_| left > 0);
                view.rows.push(mark(row));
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
            if opts.remove_drawn && local.is_some() {
                view.rows.retain(|r| r.count > 0);
            }
            if opts.sideboards {
                view.sideboards = sideboards(db, &d.deck, &drawn, &in_hand);
            }
        }
        // Without a list we can still show what you've drawn so far.
        None => {
            view.rows = drawn.iter().map(|(id, &n)| mark(make_row(db, id, n))).collect();
            if local.is_none() {
                view.subtitle = "Queue a game, or pick a deck in HS Tracker".into();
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
            // "Deathwing, Worldbreaker" -> "Deathwing": rows are narrow.
            name: creator.map_or_else(
                || "Unknown card".to_string(),
                |c| format!("Unknown · {}", c.split(',').next().unwrap_or(&c)),
            ),
            count: n,
            draw_chance: chance(n),
            unknown: true,
            ..blank_row()
        });
    }
    sort(&mut view.rows);
    sort(&mut view.created_rows);
    view.created_rows.iter_mut().for_each(|r| r.created = true);
    if let Some(pid) = local.filter(|_| opts.deck_positions) {
        // In deck order, not sorted: the top row is the next draw.
        let rows = |known: Option<&Vec<(u32, String)>>| {
            known.into_iter().flatten().map(|(_, id)| mark(make_row(db, id, 1))).collect()
        };
        view.top_rows = rows(game.deck_top.get(pid as usize));
        view.bottom_rows = rows(game.deck_bottom.get(pid as usize));
    }
    view
}

/// The deck's sideboards, greyed out once the card they belong to has been played.
pub fn sideboards(db: &CardDb, deck: &DeckCode, drawn: &HashMap<&str, u32>, in_hand: &HashMap<&str, u32>) -> Vec<(String, Vec<Row>)> {
    let mut owners: Vec<u32> = deck.sideboards.iter().map(|&(_, _, owner)| owner).collect();
    owners.sort_unstable();
    owners.dedup();
    owners
        .into_iter()
        .map(|owner| {
            let card = db.by_dbf(owner);
            let name = card.map_or_else(|| format!("Card #{owner}"), |c| c.name.clone());
            let played = card.is_some_and(|c| {
                let id = db.canonical_id(&c.id);
                let copies = deck.cards.iter().find(|&&(dbf, _)| dbf == owner).map_or(1, |&(_, n)| n);
                let gone = drawn.get(id).copied().unwrap_or(0).saturating_sub(in_hand.get(id).copied().unwrap_or(0));
                gone >= copies
            });
            let mut rows: Vec<Row> = deck
                .sideboards
                .iter()
                .filter(|&&(_, _, o)| o == owner)
                .map(|&(dbf, n, _)| match db.by_dbf(dbf) {
                    Some(c) => make_row(db, &c.id, if played { 0 } else { n }),
                    None => Row { name: format!("Card #{dbf}"), count: n, ..blank_row() },
                })
                .collect();
            sort(&mut rows);
            // "E.T.C., Band Manager" -> "E.T.C.": the heading is narrow.
            (format!("With {}", name.split(',').next().unwrap_or(&name)), rows)
        })
        .collect()
}

/// The opponent: which of their deck cards they've shown, and what they've played that they generated.
pub fn opponent_view(game: &Game, db: &CardDb) -> PanelView {
    opponent_view_with(game, db, None, ViewOptions::default())
}

/// `linked`: their deck list, when the user pasted it, to show what's left of it.
pub fn opponent_view_with(game: &Game, db: &CardDb, linked: Option<&DeckCode>, opts: ViewOptions) -> PanelView {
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
        view.title += &format!(" · {}", crate::cards::class_name(class));
    }
    let (hand, deck_left) = (game.zone_count(opp, "HAND"), game.zone_count(opp, "DECK"));
    view.counts = Some((hand, deck_left));
    view.status = game_status(game, false);
    view.subtitle = format!("Hand {hand} · Deck {deck_left}");
    if !view.status.is_empty() {
        view.subtitle += &format!(" · {}", view.status);
    }

    let mut from_deck: HashMap<&str, u32> = HashMap::new();
    let mut created: HashMap<&str, u32> = HashMap::new();
    let mut known: HashMap<&str, u32> = HashMap::new();
    for e in game.entities.values() {
        if e.is_starting_deck_card() && e.initial_controller == Some(opp) {
            if e.zone() == "DECK" {
                // Revealed but still in the deck (e.g. by a Joust); count it as "known".
                if let Some(id) = e.card_id.as_deref() {
                    *known.entry(id).or_default() += 1;
                }
            } else if let Some(id) = e.deck_card_id() {
                *from_deck.entry(id).or_default() += 1;
            }
        } else if e.controller() == Some(opp) {
            match (e.zone(), e.card_id.as_deref()) {
                ("DECK", Some(id)) => *known.entry(id).or_default() += 1,
                (_, Some(id)) if e.was_in_hand && !matches!(e.card_type(), "ENCHANTMENT" | "HERO_POWER") => {
                    *created.entry(id).or_default() += 1
                }
                _ => {}
            }
        }
    }
    match linked {
        // Their list, counting down as they show cards from it.
        Some(list) => {
            view.subtitle += " · linked deck";
            let mut unmatched: HashMap<&str, u32> = HashMap::new();
            for (id, n) in &from_deck {
                *unmatched.entry(db.canonical_id(id)).or_default() += n;
            }
            for &(dbf, copies) in &list.cards {
                let Some(card) = db.by_dbf(dbf) else {
                    view.rows.push(Row { name: format!("Card #{dbf}"), count: copies, ..blank_row() });
                    continue;
                };
                let used = unmatched.remove(db.canonical_id(&card.id)).unwrap_or(0);
                view.rows.push(make_row(db, &card.id, copies.saturating_sub(used)));
            }
            let stray: u32 = unmatched.values().sum();
            if stray > 0 {
                let what = if stray == 1 { "1 card they played isn't".to_string() } else { format!("{stray} cards they played aren't") };
                view.warning = Some(format!("{what} in the linked list."));
            }
        }
        None => view.rows = from_deck.iter().map(|(id, &n)| make_row(db, id, n)).collect(),
    }
    if opts.opponent_created {
        view.created_rows = created.iter().map(|(id, &n)| Row { created: true, ..make_row(db, id, n) }).collect();
    }
    if opts.opponent_known_in_deck {
        view.known_in_deck = known.iter().map(|(id, &n)| make_row(db, id, n)).collect();
    }
    sort(&mut view.rows);
    sort(&mut view.created_rows);
    sort(&mut view.known_in_deck);
    view
}

pub fn opponent_hand(game: &Game, db: &CardDb) -> Vec<HandCard> {
    let Some(opp) = game.opponent_id() else { return Vec::new() };
    // As shown on screen: the markers change when the cards do, not seconds before.
    game.shown_hand(opp)
        .into_iter()
        .map(|(entity, e)| {
            let mut marks = Vec::new();
            let created = !e.is_coin() && e.generated_at_birth && e.creator().is_some();
            if e.is_coin() {
                marks.push(Mark::Coin);
            } else if created {
                marks.push(Mark::Created(creator_name(game, db, e).unwrap_or_else(|| "a card".into())));
            }
            if e.mulligan_replacement {
                marks.push(Mark::Mulligan);
            }
            if e.returned {
                marks.push(Mark::Returned);
            }
            if e.is_stolen() {
                marks.push(Mark::Stolen);
            }
            let card_of = |id: Option<u32>| game.entities.get(&id?)?.card_id.clone();
            let drawer = card_of(e.drawn_by).filter(|_| !created);
            if let Some(by) = &drawer {
                marks.push(Mark::DrawnBy(db.name(by).to_string()));
            }
            if e.tag("FORGED") == Some("1") {
                marks.push(Mark::Forged);
            }
            let turn = e.entered_hand_turn.unwrap_or(0).div_ceil(2);
            if turn == 0 && marks.is_empty() {
                marks.push(Mark::Kept);
            }
            // Known while it's still in their hand in the game: one the game has already
            // played stays face down here until the screen shows it played.
            let card_id = e.card_id.clone().filter(|_| !e.is_coin() && e.zone() == "HAND");
            // HDT pictures the card itself when it's known, else what created it, else
            // what drew it.
            let source = card_id.clone().or_else(|| if created { card_of(e.creator()) } else { None }).or(drawer);
            HandCard { entity, turn, marks, card_id, source }
        })
        .collect()
}

pub fn secret_groups(game: &Game, db: &CardDb) -> Vec<SecretGroup> {
    let Some(opp) = game.opponent_id() else { return Vec::new() };
    let hero_class = game.hero_card(opp).and_then(|h| db.get(h)?.card_class.clone()).unwrap_or_default();
    let mut by_class: BTreeMap<String, Vec<&crate::secrets::HiddenSecret>> = BTreeMap::new();
    for s in &game.secrets {
        let Some(e) = game.entities.get(&s.entity) else { continue };
        if e.card_id.is_some() || e.zone() != "SECRET" {
            continue;
        }
        let class = e.tag("CLASS").filter(|c| !c.is_empty() && *c != "NEUTRAL").map_or(hero_class.clone(), str::to_string);
        by_class.entry(class).or_default().push(s);
    }
    by_class
        .into_iter()
        .map(|(class, secrets)| {
            let options = db
                .secrets(&class, game.format_type.as_deref())
                .into_iter()
                .map(|card| {
                    let text = card.text.as_deref().unwrap_or_default();
                    let trigger = trigger_of(text);
                    SecretOption {
                        card_id: card.id.clone(),
                        name: card.name.clone(),
                        ruled_out: trigger.is_some_and(|t| secrets.iter().all(|s| s.rules_out(t, text))),
                    }
                })
                .collect();
            SecretGroup { class, count: secrets.len(), options }
        })
        .collect()
}

/// Card IDs a player is known to have (anywhere), for picking relevant counters.
fn known_cards(game: &Game, player: u32) -> Vec<&str> {
    game.entities
        .values()
        .filter(|e| e.controller() == Some(player) || e.initial_controller == Some(player))
        .filter_map(|e| e.card_id.as_deref())
        .collect()
}

fn status(game: &Game, db: &CardDb, player: u32, cards: &[&str]) -> Status {
    let deck_empty = game.zone_count(player, "DECK") == 0;
    // Unset tags read as 0: treat that as the usual value.
    let changed = |value: i64, usual: i64| Some(value).filter(|&v| v != 0 && v != usual);
    // Battlegrounds heroes start at all sorts of health, and max mana is 99 there
    // (gold is what counts), so neither is shown.
    let health = game.hero(player).map_or(0, |h| h.int_tag("HEALTH"));
    Status {
        counters: counters(game, db, player, cards),
        attack: game.board_attack(player),
        fatigue: deck_empty.then(|| game.player_tag(player, "FATIGUE") + 1),
        max_mana: changed(game.player_tag(player, "MAXRESOURCES"), 10).filter(|_| !game.is_battlegrounds()),
        max_health: changed(health, 30).filter(|_| !game.is_battlegrounds()),
        max_hand: changed(game.player_tag(player, "MAXHANDSIZE"), 10),
        effects: effects(game, db, player),
    }
}

/// Enchantments in play on the player or their hero. Ones without card text are
/// the game's bookkeeping (visual effects, trackers), not effects to show.
fn effects(game: &Game, db: &CardDb, player: u32) -> Vec<Effect> {
    let targets: Vec<u32> = [game.player(player).map(|p| p.entity_id), game.player_entity(player).and_then(|p| p.tag("HERO_ENTITY")?.parse().ok())]
        .into_iter()
        .flatten()
        .collect();
    let mut out: Vec<Effect> = Vec::new();
    let mut ids: Vec<&u32> = game.entities.keys().collect();
    ids.sort_unstable(); // oldest first
    for e in ids.into_iter().filter_map(|id| game.entities.get(id)) {
        let attached: Option<u32> = e.tag("ATTACHED").and_then(|v| v.parse().ok());
        if e.card_type() != "ENCHANTMENT" || e.zone() != "PLAY" || !attached.is_some_and(|a| targets.contains(&a)) {
            continue;
        }
        let Some(card) = e.card_id.as_deref().and_then(|id| db.get(id)) else { continue };
        // Not the game's own bookkeeping ("… [DNT]": do not translate, never shown).
        if card.text.as_deref().is_none_or(|t| t.trim().is_empty()) || card.name.contains("DNT") {
            continue;
        }
        let source = e.creator().and_then(|c| game.entities.get(&c)?.card_id.clone());
        match out.iter_mut().find(|x| x.name == card.name) {
            Some(x) => x.count += 1,
            None => out.push(Effect { name: card.name.clone(), source, count: 1 }),
        }
    }
    out
}

fn timers(game: &Game, now: Option<f64>) -> Option<Timers> {
    let local = game.local_player?;
    let opp = game.opponent_id()?;
    let start = game.turn_start?;
    let current = game.current_player?;
    let elapsed = (now? - start.rem_euclid(86400.0)).rem_euclid(86400.0);
    // An old log being read back: no clock to show.
    if elapsed > 3.0 * 3600.0 {
        return None;
    }
    // PlayerIDs are 1 and 2 in normal games, but don't trust that with an index.
    let mut yours = *game.time_used.get(local as usize)?;
    let mut theirs = *game.time_used.get(opp as usize)?;
    if current == local {
        yours += elapsed;
    } else {
        theirs += elapsed;
    }
    Some(Timers { turn: elapsed, yours, theirs, your_turn: current == local })
}

/// Name of the card that created `e` (shown on hidden cards so you know where they came from).
fn creator_name(game: &Game, db: &CardDb, e: &Entity) -> Option<String> {
    let card_id = game.entities.get(&e.creator()?)?.card_id.as_deref()?;
    Some(db.name(card_id).to_string())
}

/// Turn number while playing; the local player's result once it's over.
fn game_status(game: &Game, with_result: bool) -> String {
    match game.result() {
        Some("WON") if with_result => "Won".into(),
        Some("LOST") if with_result => "Lost".into(),
        Some(_) if with_result => "Tied".into(),
        Some(_) => "Game over".into(),
        None if game.turn > 0 => format!("Turn {}", game.player_turns()),
        None => String::new(),
    }
}

fn blank_row() -> Row {
    Row {
        card_id: String::new(),
        name: String::new(),
        cost: 0,
        rarity: Rarity::Free,
        count: 0,
        dimmed: false,
        draw_chance: None,
        unknown: false,
        in_hand: 0,
        last_drawn: false,
        discarded: 0,
        created: false,
    }
}

pub fn make_row(db: &CardDb, card_id: &str, count: u32) -> Row {
    let card = db.get(card_id);
    Row {
        card_id: card_id.to_string(),
        name: card.map_or_else(|| card_id.to_string(), |c| c.name.clone()),
        cost: card.map_or(0, |c| c.cost),
        rarity: card.map_or(Rarity::Free, |c| c.rarity()),
        count,
        dimmed: count == 0,
        ..blank_row()
    }
}

/// Sorts by cost then name (unknown cards last), and folds together rows that look
/// identical: different card IDs can share a name and cost (e.g. a generated card's variants).
fn sort(rows: &mut Vec<Row>) {
    rows.sort_by(|a, b| (a.unknown, a.cost, &a.name).cmp(&(b.unknown, b.cost, &b.name)));
    rows.dedup_by(|later, kept| {
        let same = later.name == kept.name && later.cost == kept.cost && later.unknown == kept.unknown;
        if same {
            kept.count += later.count;
            kept.dimmed = kept.count == 0;
            kept.in_hand = kept.in_hand.max(later.in_hand);
            kept.discarded = kept.discarded.max(later.discarded);
            kept.last_drawn |= later.last_drawn;
            kept.draw_chance = match (kept.draw_chance, later.draw_chance) {
                (Some(a), Some(b)) => Some(a + b),
                (a, b) => a.or(b),
            };
        }
        same
    });
}

/// Battlegrounds lobbies have this many tribes.
const LOBBY_TRIBES: usize = 5;

/// The tribes in this Battlegrounds lobby, worked out as the game goes: a pool minion
/// of a single tribe that turns up anywhere (offered in the tavern, on any board) is of
/// one of the lobby's tribes. Known once five tribes have each had two different
/// minions seen (more than five, which shouldn't happen, keeps the five seen most);
/// None until then.
pub fn bg_lobby_tribes(game: &Game, db: &CardDb) -> Option<Vec<String>> {
    let mut seen: HashMap<&str, HashSet<&str>> = HashMap::new();
    for e in game.entities.values() {
        let Some(card) = e.card_id.as_deref().and_then(|id| db.get(db.bg_normal_id(id))) else { continue };
        if card.bg_pool_minion && card.races.len() == 1 && card.races[0] != "ALL" {
            seen.entry(card.races[0].as_str()).or_default().insert(card.id.as_str());
        }
    }
    let mut tribes: Vec<(&str, usize)> = seen.into_iter().map(|(r, s)| (r, s.len())).filter(|&(_, n)| n >= 2).collect();
    if tribes.len() < LOBBY_TRIBES {
        return None;
    }
    tribes.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    let mut out: Vec<String> = tribes.into_iter().take(LOBBY_TRIBES).map(|(r, _)| r.to_string()).collect();
    out.sort();
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::power::parse_line;

    /// The lobby's tribes come from the minions seen: none until five tribes have two
    /// minions each; golden copies count as their normal minion, and a minion of every
    /// tribe says nothing.
    #[test]
    fn works_out_the_lobby_tribes() {
        let tribes = ["BEAST", "DEMON", "DRAGON", "MECHANICAL", "MURLOC", "PIRATE"];
        let mut cards = Vec::new();
        for (i, t) in tribes.iter().enumerate() {
            for j in 0..2 {
                let dbf = 10 * i + j * 2 + 1;
                cards.push(format!(r#"{{"id":"{t}_{j}","dbfId":{dbf},"name":"{t} {j}","races":["{t}"],"techLevel":1,"isBattlegroundsPoolMinion":true}}"#));
                cards.push(format!(r#"{{"id":"{t}_{j}_G","dbfId":{},"name":"{t} {j}","races":["{t}"],"techLevel":1,"battlegroundsNormalDbfId":{dbf}}}"#, dbf + 1));
            }
        }
        cards.push(r#"{"id":"AMALGAM","dbfId":900,"name":"Amalgam","races":["ALL"],"techLevel":1,"isBattlegroundsPoolMinion":true}"#.into());
        let db = CardDb::from_json(format!("[{}]", cards.join(",")).as_bytes()).unwrap();
        let mut game = Game::default();
        let mut next = 100;
        let mut show = |game: &mut Game, card: &str| {
            next += 1;
            for l in [format!("FULL_ENTITY - Creating ID={next} CardID={card}"), "    tag=CARDTYPE value=MINION".into()] {
                if let Some(ev) = parse_line(&format!("D 00:00:00.0 GameState.DebugPrintPower() - {l}")) {
                    game.apply(ev);
                }
            }
        };
        for t in &tribes[..4] {
            show(&mut game, &format!("{t}_0"));
            show(&mut game, &format!("{t}_1_G"));
        }
        show(&mut game, "MURLOC_0");
        show(&mut game, "AMALGAM");
        assert_eq!(bg_lobby_tribes(&game, &db), None, "Murlocs have shown only one minion");
        show(&mut game, "MURLOC_1");
        assert_eq!(bg_lobby_tribes(&game, &db), Some(["BEAST", "DEMON", "DRAGON", "MECHANICAL", "MURLOC"].map(String::from).to_vec()));
    }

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
mod list_tests {
    use super::*;
    use crate::power::parse_line;

    fn db() -> CardDb {
        CardDb::from_json(
            br#"[{"id":"A","dbfId":1,"name":"Alpha","cost":1},
                 {"id":"B","dbfId":2,"name":"Beta","cost":2},
                 {"id":"C","dbfId":3,"name":"Gamma","cost":3},
                 {"id":"ETC","dbfId":7,"name":"E.T.C., Band Manager","cost":5},
                 {"id":"BAND","dbfId":8,"name":"Band Member","cost":4},
                 {"id":"CS2_017","dbfId":9,"name":"Shapeshift","cost":0},
                 {"id":"CS2_017o","dbfId":10,"name":"Extra Attack","text":"Your hero has extra Attack this turn."},
                 {"id":"VAC_422e","dbfId":11,"name":"Tourist VFX Enchantment"}]"#,
        )
        .unwrap()
    }

    /// We're player 2; the opponent (player 1) plays an Alpha and a Gamma from their deck.
    fn game(lines: &[&str]) -> Game {
        let mut game = Game::default();
        let setup = [
            "CREATE_GAME",
            "    GameEntity EntityID=1",
            "    Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=1]",
            "    Player EntityID=3 PlayerID=2 GameAccountId=[hi=1 lo=2]",
        ];
        for l in setup.iter().chain(lines) {
            if let Some(ev) = parse_line(&format!("D 00:00:00.0 GameState.DebugPrintPower() - {l}")) {
                game.apply(ev);
            }
        }
        game
    }

    /// HDT's board entry order: both boards (and weapons) ranked together by when each
    /// card came into play, minions left to right.
    #[test]
    fn board_order_ranks_both_boards_together() {
        let game = game(&[
            "    FULL_ENTITY - Creating ID=4 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=1",
            "    FULL_ENTITY - Creating ID=5 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=1",
            "    FULL_ENTITY - Creating ID=6 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=2",
            "BLOCK_START BlockType=TRIGGER Entity=GameEntity EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
            "    SHOW_ENTITY - Updating Entity=6 CardID=B",
            "        tag=ZONE value=HAND",
            "BLOCK_END",
            // theirs first, then ours, then theirs again to the left of the first
            "SHOW_ENTITY - Updating Entity=4 CardID=A",
            "    tag=CARDTYPE value=MINION",
            "    tag=ZONE_POSITION value=1",
            "    tag=ZONE value=PLAY",
            "TAG_CHANGE Entity=6 tag=CARDTYPE value=MINION",
            "TAG_CHANGE Entity=6 tag=ZONE value=PLAY",
            "TAG_CHANGE Entity=6 tag=ZONE_POSITION value=1",
            "SHOW_ENTITY - Updating Entity=5 CardID=C",
            "    tag=CARDTYPE value=MINION",
            "    tag=ZONE_POSITION value=1",
            "    tag=ZONE value=PLAY",
            "TAG_CHANGE Entity=4 tag=ZONE_POSITION value=2",
        ]);
        let order = board_order(&game);
        assert_eq!(order.opponent, vec![3, 1], "the newest on the left, the first on the right");
        assert_eq!(order.player, vec![2]);
        assert_eq!(order.player_weapon, None);
    }

    #[test]
    fn linked_opponent_deck_counts_down() {
        let game = game(&[
            "    FULL_ENTITY - Creating ID=4 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=1",
            "    FULL_ENTITY - Creating ID=5 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=1",
            "    FULL_ENTITY - Creating ID=6 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=2",
            "BLOCK_START BlockType=TRIGGER Entity=GameEntity EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
            "    SHOW_ENTITY - Updating Entity=6 CardID=B",
            "        tag=ZONE value=HAND",
            "BLOCK_END",
            "SHOW_ENTITY - Updating Entity=4 CardID=A",
            "    tag=ZONE value=PLAY",
            "SHOW_ENTITY - Updating Entity=5 CardID=C",
            "    tag=ZONE value=PLAY",
        ]);
        let list = DeckCode { format: 1, heroes: vec![], cards: vec![(1, 2), (2, 1)], sideboards: vec![] };
        let view = opponent_view_with(&game, &db(), Some(&list), ViewOptions::default());
        let rows: Vec<_> = view.rows.iter().map(|r| (r.name.as_str(), r.count)).collect();
        assert_eq!(rows, vec![("Alpha", 1), ("Beta", 1)]);
        assert_eq!(view.warning.as_deref(), Some("1 card they played isn't in the linked list."));
        assert!(view.subtitle.ends_with("linked deck"), "{}", view.subtitle);
    }

    /// Like the Druid games with Ysera, Emerald Aspect: max mana goes to 15 for both
    /// players, and Malfurion's max health to 40.
    #[test]
    fn shows_max_resources_only_when_changed() {
        let game = game(&[
            "    FULL_ENTITY - Creating ID=6 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=2",
            "    FULL_ENTITY - Creating ID=20 CardID=HERO_06",
            "        tag=CONTROLLER value=2",
            "        tag=CARDTYPE value=HERO",
            "        tag=HEALTH value=30",
            "        tag=ZONE value=PLAY",
            "    TAG_CHANGE Entity=3 tag=HERO_ENTITY value=20",
            "    TAG_CHANGE Entity=2 tag=MAXRESOURCES value=10",
            "    TAG_CHANGE Entity=3 tag=MAXRESOURCES value=10",
            "BLOCK_START BlockType=TRIGGER Entity=GameEntity EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
            "    SHOW_ENTITY - Updating Entity=6 CardID=A",
            "        tag=ZONE value=HAND",
            "BLOCK_END",
        ]);
        let before = overlay(&game, &db(), None, None, ViewOptions::default(), None);
        assert_eq!((before.player_status.max_mana, before.player_status.max_health), (None, None), "usual values aren't shown");

        let mut game = game;
        for l in ["TAG_CHANGE Entity=3 tag=MAXRESOURCES value=15", "TAG_CHANGE Entity=2 tag=MAXRESOURCES value=15", "TAG_CHANGE Entity=20 tag=HEALTH value=40"] {
            if let Some(ev) = parse_line(&format!("D 00:00:00.0 GameState.DebugPrintPower() - {l}")) {
                game.apply(ev);
            }
        }
        let after = overlay(&game, &db(), None, None, ViewOptions::default(), None);
        assert_eq!((after.player_status.max_mana, after.player_status.max_health), (Some(15), Some(40)));
        assert_eq!(after.opponent_status.max_mana, Some(15));
        assert_eq!(after.player_status.max_hand, None);
    }

    /// Shaped like a real game: Shapeshift's "Extra Attack" lands on the hero, a
    /// cosmetic enchantment with no text on the player entity.
    #[test]
    fn lists_active_effects_on_you_and_your_hero() {
        let game = game(&[
            "    FULL_ENTITY - Creating ID=6 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=2",
            "    FULL_ENTITY - Creating ID=20 CardID=HERO_06",
            "        tag=CONTROLLER value=2",
            "        tag=CARDTYPE value=HERO",
            "        tag=ZONE value=PLAY",
            "    FULL_ENTITY - Creating ID=21 CardID=CS2_017",
            "        tag=CONTROLLER value=2",
            "        tag=CARDTYPE value=HERO_POWER",
            "        tag=ZONE value=PLAY",
            "    TAG_CHANGE Entity=3 tag=HERO_ENTITY value=20",
            "BLOCK_START BlockType=TRIGGER Entity=GameEntity EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
            "    SHOW_ENTITY - Updating Entity=6 CardID=A",
            "        tag=ZONE value=HAND",
            "BLOCK_END",
            "BLOCK_START BlockType=PLAY Entity=21 EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
            "    FULL_ENTITY - Creating ID=30 CardID=CS2_017o",
            "        tag=CONTROLLER value=2",
            "        tag=CARDTYPE value=ENCHANTMENT",
            "        tag=ATTACHED value=20",
            "        tag=CREATOR value=21",
            "        tag=ZONE value=PLAY",
            "    FULL_ENTITY - Creating ID=31 CardID=VAC_422e",
            "        tag=CONTROLLER value=2",
            "        tag=CARDTYPE value=ENCHANTMENT",
            "        tag=ATTACHED value=3",
            "        tag=ZONE value=PLAY",
            "BLOCK_END",
        ]);
        let view = overlay(&game, &db(), None, None, ViewOptions::default(), None);
        assert_eq!(
            view.player_status.effects,
            vec![Effect { name: "Extra Attack".into(), source: Some("CS2_017".into()), count: 1 }],
            "the cosmetic one has no text, so it's left out"
        );
        assert!(view.opponent_status.effects.is_empty());
    }

    #[test]
    fn sideboard_is_greyed_out_once_its_card_is_played() {
        let deck = DeckCode { format: 1, heroes: vec![], cards: vec![(7, 1)], sideboards: vec![(8, 1, 7)] };
        let active = ActiveDeck { name: "Test".into(), code: String::new(), deck, store_id: None };
        let in_deck = game(&[
            "    FULL_ENTITY - Creating ID=6 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=2",
        ]);
        let view = player_view(&in_deck, &db(), Some(&active));
        assert_eq!(view.sideboards.len(), 1);
        assert_eq!(view.sideboards[0].0, "With E.T.C.");
        assert_eq!((view.sideboards[0].1[0].name.as_str(), view.sideboards[0].1[0].count), ("Band Member", 1));

        let played = game(&[
            "    FULL_ENTITY - Creating ID=6 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=2",
            "BLOCK_START BlockType=TRIGGER Entity=GameEntity EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
            "    SHOW_ENTITY - Updating Entity=6 CardID=ETC",
            "        tag=ZONE value=HAND",
            "BLOCK_END",
            "TAG_CHANGE Entity=6 tag=ZONE value=PLAY",
        ]);
        let view = player_view(&played, &db(), Some(&active));
        assert!(view.sideboards[0].1.iter().all(|r| r.dimmed), "{:?}", view.sideboards);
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
            store_id: None,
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
