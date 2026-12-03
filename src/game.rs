//! Game state rebuilt from Power.log events: every entity with its latest tags, plus
//! what the overlay needs on top of that (turn clock, plays and attacks, where each
//! card in hand came from, the enemy's face-down secrets).

use crate::power::{EntityRef, PowerEvent};
use crate::secrets::{Action, HiddenSecret, Trigger};
use std::collections::HashMap;

/// What Hearthstone calls a player whose BattleTag it hasn't sent yet.
pub const UNKNOWN_PLAYER: &str = "UNKNOWN HUMAN PLAYER";

#[derive(Debug, Clone, Default)]
pub struct Entity {
    /// Current card, if known to us.
    pub card_id: Option<String>,
    /// What the card was when first revealed. Transforms (CHANGE_ENTITY) don't touch it,
    /// so a deck card that changes in hand still counts against the right deck slot.
    pub orig_card_id: Option<String>,
    pub tags: HashMap<String, String>,
    /// Created in the initial entity dump, before anything has been played.
    pub created_during_setup: bool,
    /// Created in the dump Hearthstone sends when it reconnects you to a game in
    /// progress. That dump re-creates every card where it is *now*.
    pub created_in_reconnect: bool,
    pub initial_zone: Option<String>,
    pub initial_controller: Option<u32>,
    pub was_in_hand: bool,
    /// Had a creator tag when created or first revealed: made by a card or the game
    /// (The Coin, Discover picks, shuffled-in cards...), not drawn from the deck list.
    pub generated_at_birth: bool,
    /// Gained a creator tag later, while sitting in the deck: an effect replaced it
    /// face down (e.g. The Fires of Zin-Azshari). It's no longer the card it was.
    pub replaced_in_deck: bool,
    /// Hearthstone's turn counter when it last went into a hand.
    pub entered_hand_turn: Option<u32>,
    /// Dealt into the hand before the first turn: the opening hand, the cards drawn in
    /// the mulligan, and the second player's Coin.
    pub in_opening_hand: bool,
    /// Sent back to the deck in the mulligan.
    pub mulliganed: bool,
    /// Drawn in place of a card sent back in the mulligan.
    pub mulligan_replacement: bool,
    /// Came back to hand from the board or the graveyard, so everyone knows what it is.
    pub returned: bool,
    /// The card whose effect drew it from the deck (not the turn's draw).
    pub drawn_by: Option<u32>,
    /// When it last came into play, counting every card that does (HDT's board entry
    /// order).
    pub board_order: Option<u64>,
    /// Hearthstone's turn counter when it was played.
    pub played_turn: Option<u32>,
    /// Went from the hand to the graveyard without being played.
    pub discarded: bool,
    /// Created before the mulligan began. The opening hands are dealt from the decks,
    /// so the only card created straight into a hand then is the second player's Coin
    /// (which the opponent gets face down, with no card ID or coin tag to go on).
    pub born_before_mulligan: bool,
}

impl Entity {
    pub fn tag(&self, tag: &str) -> Option<&str> {
        self.tags.get(tag).map(String::as_str)
    }
    pub fn int_tag(&self, tag: &str) -> i64 {
        self.tag(tag).and_then(|v| v.parse().ok()).unwrap_or(0)
    }
    pub fn zone(&self) -> &str {
        self.tag("ZONE").unwrap_or("")
    }
    pub fn controller(&self) -> Option<u32> {
        self.tag("CONTROLLER")?.parse().ok()
    }
    pub fn card_type(&self) -> &str {
        self.tag("CARDTYPE").unwrap_or("")
    }
    /// One of the cards the player queued with, and still that card (not generated
    /// during the game, and not replaced face down while in the deck).
    pub fn is_starting_deck_card(&self) -> bool {
        if !self.created_during_setup || self.generated_at_birth || self.replaced_in_deck {
            return false;
        }
        if self.created_in_reconnect {
            // After a reconnect, cards already drawn or played start out in hand, in play
            // or in the graveyard, so zone tells us nothing. Generated cards carry a
            // creator tag (even The Coin); cards from the deck never do. Hidden cards have
            // no tags yet: they count as deck cards until a reveal says otherwise.
            return !matches!(self.card_type(), "HERO" | "HERO_POWER" | "ENCHANTMENT")
                && !matches!(self.initial_zone.as_deref(), None | Some("SETASIDE"));
        }
        self.initial_zone.as_deref() == Some("DECK")
    }
    pub fn deck_card_id(&self) -> Option<&str> {
        self.orig_card_id.as_deref().or(self.card_id.as_deref())
    }
    /// The entity (card, hero power, ...) that made this one.
    pub fn creator(&self) -> Option<u32> {
        self.tag("DISPLAYED_CREATOR").or_else(|| self.tag("CREATOR"))?.parse().ok().filter(|&id| id > 1)
    }
    pub fn is_coin(&self) -> bool {
        self.tag("COIN_CARD") == Some("1")
            || self.card_id.as_deref() == Some("GAME_005")
            || (self.born_before_mulligan && !self.created_in_reconnect && self.initial_zone.as_deref() == Some("HAND"))
    }
    /// Now controlled by the player who didn't start with it.
    pub fn is_stolen(&self) -> bool {
        self.initial_controller.is_some() && self.controller() != self.initial_controller
    }
}

/// See [`Game::opening_hand`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OpeningHand {
    pub offered: Vec<String>,
    pub kept: Vec<String>,
    pub drawn: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Player {
    pub entity_id: u32,
    pub player_id: u32,
    pub name: Option<String>,
}

impl Player {
    pub fn name_known(&self) -> bool {
        self.name.as_deref().is_some_and(|n| n != UNKNOWN_PLAYER)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A card or hero power was played. `turn` is Hearthstone's counter.
    Played { turn: u32, player: u32, entity: u32, target: Option<u32> },
    Attack { turn: u32, attacker: u32, defender: u32 },
    /// A card changed zones ("" when it was just made): drawn (DECK to HAND), summoned
    /// (into PLAY), died (PLAY to GRAVEYARD)… `setup` before play began (the deck being
    /// dealt, the mulligan).
    Moved { turn: u32, entity: u32, from: String, to: String, setup: bool },
}

/// An opponent's board in Battlegrounds as it was when your last combat with them
/// began (before the first attack).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BgBoard {
    /// Hearthstone's turn counter then (combats are the even turns).
    pub turn: u32,
    pub minions: Vec<BgMinion>,
}

/// One minion on a remembered Battlegrounds board.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BgMinion {
    pub card_id: String,
    pub attack: i64,
    pub health: i64,
    pub golden: bool,
    pub taunt: bool,
    pub divine_shield: bool,
    pub reborn: bool,
    pub venomous: bool,
    pub windfury: bool,
    /// Poisonous (always), as against Venomous (once); `venomous` is set for both.
    pub poisonous: bool,
    pub mega_windfury: bool,
}

/// A Battlegrounds combat as it begins (its first attack): both boards, both tavern
/// tiers and heroes' health, and who attacks first. Bob's Buddy plays it out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BgCombat {
    /// Hearthstone's turn counter then.
    pub turn: u32,
    pub mine: Vec<BgMinion>,
    pub theirs: Vec<BgMinion>,
    pub my_tier: i64,
    pub their_tier: i64,
    pub i_attack_first: bool,
    /// Health and armor.
    pub my_health: i64,
    pub their_health: i64,
    /// What each side brings besides its minions.
    pub my_side: BgSide,
    pub their_side: BgSide,
}

/// A Battlegrounds player's state that counts in combat besides the minions.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BgSide {
    /// The Deity that wakes once enough of the player's Aberrations die.
    pub deity: Option<BgDeity>,
    /// "Your Undead have +N Attack this game", for the Undead summoned in combat.
    pub undead_attack: i64,
    /// The player's Eternal Knights that died this game.
    pub knights_dead: i64,
}

/// A sleeping Deity: the card (by its database ID), its stats, and how many more of
/// the player's Aberrations must die this combat to wake it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BgDeity {
    pub dbf_id: u32,
    pub attack: i64,
    pub health: i64,
    pub left: i64,
}

#[derive(Debug, Clone, Default)]
pub struct Game {
    /// Bumped on every CREATE_GAME.
    pub generation: u32,
    pub active: bool,
    pub entities: HashMap<u32, Entity>,
    pub players: Vec<Player>,
    pub game_entity_id: u32,
    /// PlayerID (1 or 2) of the person running the tracker.
    pub local_player: Option<u32>,
    pub game_type: Option<String>,
    pub format_type: Option<String>,
    /// Hearthstone's turn counter: both players' turns, so 2x "your turns".
    pub turn: u32,
    pub complete: bool,
    /// This game was picked up mid-way: Hearthstone reconnected to it after a restart
    /// or disconnect. Spotted by the game entity being created with a turn number.
    pub reconnected: bool,
    /// Log time of the latest line, in seconds since midnight of the day the log
    /// started (so it keeps counting past midnight).
    pub time: f64,
    pub start_time: Option<f64>,
    pub end_time: Option<f64>,
    /// BEGIN_MULLIGAN, MAIN_ACTION, ...
    pub step: String,
    /// The first turn has begun: the opening hands and the mulligan are behind us.
    pub play_started: bool,
    /// The mulligan has begun: the opening hands are dealt.
    mulligan_begun: bool,
    /// PlayerID of the player who went first (the other one got The Coin).
    pub first_player: Option<u32>,
    /// PlayerID whose turn it is.
    pub current_player: Option<u32>,
    /// When the current turn began (log time).
    pub turn_start: Option<f64>,
    /// Seconds each PlayerID has spent on their turns (index 1 and 2).
    pub time_used: [f64; 3],
    /// Damage each PlayerID's hero has taken on their own turns (index 1 and 2), for
    /// the cards that count it (Imprisoned Horror, Party Planner Vona).
    pub self_damage: [i64; 3],
    pub conceded: Vec<u32>,
    pub events: Vec<Event>,
    /// The enemy's face-down secrets.
    pub secrets: Vec<HiddenSecret>,
    /// The card each PlayerID drew most recently (index 1 and 2).
    pub last_drawn: [Option<u32>; 3],
    /// Watching someone else's game: "you" are the player being spectated. Set
    /// before the game is created, so it outlives `CREATE_GAME`.
    pub spectating: bool,
    /// Cards known to be on top of each PlayerID's deck, top first, and at the
    /// bottom (entity, card). Only filled in for what the local player could see.
    pub deck_top: [Vec<(u32, String)>; 3],
    pub deck_bottom: [Vec<(u32, String)>; 3],

    /// Deck cards copied during the current top-level action, with the copy's card.
    /// Dredge looks at the bottom cards this way, then reveals the one it puts on top.
    peeked: Vec<(u32, Option<String>)>,
    /// Entity that indented `tag=` lines apply to.
    current: Option<u32>,
    current_is_reveal: bool,
    /// The current block creates the entity or first reveals it, so its tags say
    /// what the card was from the start.
    current_is_birth: bool,
    setup_done: bool,
    pending_choice_name: Option<String>,
    raw_time: f64,
    day_offset: f64,
    block_depth: u32,
    /// The entity behind each open block, innermost last.
    block_sources: Vec<Option<u32>>,
    /// The top-level action being played out, judged against the enemy's secrets
    /// when it ends.
    action: Option<Action>,
    /// Where cards are on screen (zone, place) while the screen hasn't caught up with
    /// the game. Hearthstone plays the game's changes out in animations, up to 12 s
    /// behind the GameState lines (measured), and prints them again as PowerTaskList
    /// lines as they're shown (`apply_shown`). A card the game moves after the first
    /// turn has begun is kept here where the screen still shows it, until the screen
    /// moves it too.
    shown: HashMap<u32, (String, i64)>,
    shown_current: Option<u32>,
    /// Log time of the last on-screen line.
    shown_time: f64,
    /// The next card to come into play gets this number.
    next_board_order: u64,
    /// The player without an account (an AI, or Battlegrounds' stand-in for opponents).
    no_account_player: Option<u32>,
    /// Battlegrounds: each opponent's board when you last fought them, by their hero.
    pub bg_boards: HashMap<String, BgBoard>,
    /// The latest Battlegrounds combat, as it began.
    pub bg_combat: Option<BgCombat>,
    /// The turn the last board was remembered in (one per combat).
    bg_board_turn: u32,
}

impl Game {
    /// Sets the time of the line about to be applied (seconds since midnight).
    pub fn set_time(&mut self, seconds_of_day: f64) {
        // A big jump backwards means the log went past midnight.
        if seconds_of_day + 12.0 * 3600.0 < self.raw_time {
            self.day_offset += 24.0 * 3600.0;
        }
        self.raw_time = seconds_of_day;
        self.time = seconds_of_day + self.day_offset;
    }

    pub fn apply(&mut self, ev: PowerEvent) {
        use PowerEvent as E;
        if !matches!(ev, E::Tag { .. }) {
            self.finish_entity_block();
        }
        match ev {
            E::CreateGame => {
                let (time, raw_time, day_offset) = (self.time, self.raw_time, self.day_offset);
                *self = Game {
                    generation: self.generation + 1,
                    active: true,
                    time,
                    raw_time,
                    day_offset,
                    start_time: Some(time),
                    spectating: self.spectating,
                    ..Game::default()
                };
            }
            E::Spectating(on) => self.spectating = on,
            E::ShuffleDeck { player_id } => {
                if let Some(top) = self.deck_top.get_mut(player_id as usize) {
                    top.clear();
                }
                if let Some(bottom) = self.deck_bottom.get_mut(player_id as usize) {
                    bottom.clear();
                }
            }
            E::GameEntity { id } => {
                self.game_entity_id = id;
                self.entity_mut(id);
                self.current = Some(id);
                // Its tag lines are the game's state at creation (see TURN in set_tag).
                self.current_is_birth = true;
            }
            E::Player { id, player_id, no_account } => {
                self.entity_mut(id);
                if !self.players.iter().any(|p| p.player_id == player_id) {
                    self.players.push(Player { entity_id: id, player_id, name: None });
                }
                if no_account {
                    self.no_account_player = Some(player_id);
                }
                self.current = Some(id);
            }
            E::FullEntity { id, card_id } => {
                let setup = !self.setup_done;
                let reconnect = setup && self.reconnected;
                let before_mulligan = !self.mulligan_begun && !self.play_started;
                let e = self.entity_mut(id);
                e.created_during_setup = setup;
                e.created_in_reconnect = reconnect;
                e.born_before_mulligan = before_mulligan;
                reveal(e, card_id);
                self.current = Some(id);
                self.current_is_birth = true;
            }
            E::UpdateEntity { entity, card_id } => {
                if let Some(id) = self.resolve(&entity) {
                    let e = self.entity_mut(id);
                    let first_reveal = e.card_id.is_none();
                    reveal(e, card_id);
                    self.current = Some(id);
                    self.current_is_birth = first_reveal;
                }
            }
            E::ShowEntity { entity, card_id } => {
                if let Some(id) = self.resolve(&entity) {
                    self.check_dredge(id, &card_id);
                    let e = self.entity_mut(id);
                    let first_reveal = e.card_id.is_none();
                    reveal(e, card_id);
                    self.current = Some(id);
                    self.current_is_reveal = true;
                    self.current_is_birth = first_reveal;
                }
            }
            E::ChangeEntity { entity, card_id } => {
                if let Some(id) = self.resolve(&entity) {
                    let e = self.entity_mut(id);
                    if !card_id.is_empty() {
                        if e.orig_card_id.is_none() {
                            e.orig_card_id = e.card_id.clone();
                        }
                        e.card_id = Some(card_id);
                    }
                    self.current = Some(id);
                }
            }
            E::HideEntity { entity, tag, value } | E::TagChange { entity, tag, value } => {
                if let Some(id) = self.resolve(&entity) {
                    self.set_tag(id, &tag, &value, false);
                }
            }
            E::Tag { tag, value } => {
                if let Some(id) = self.current {
                    self.set_tag(id, &tag, &value, self.current_is_birth);
                }
            }
            E::BlockStart { block_type, entity, target } => {
                self.setup_done = true;
                // Battlegrounds: the opponent's board as combat begins (the first attack).
                // (Attacks in the tavern, from some minions' effects, aren't a combat: the
                // game's BOARD_VISUAL_STATE is 2 in combat, 1 while shopping.)
                let phase = self.entities.get(&self.game_entity_id).map_or(0, |g| g.int_tag("BOARD_VISUAL_STATE"));
                if block_type == "ATTACK" && self.is_battlegrounds() && self.bg_board_turn != self.turn && phase != 1 {
                    self.bg_board_turn = self.turn;
                    let attacker = entity.as_ref().and_then(|r| self.resolve(r)).and_then(|id| self.entities.get(&id)).and_then(|e| e.controller());
                    self.remember_bg_board(attacker);
                }
                if self.block_depth == 0 {
                    self.begin_action(&block_type, entity.as_ref(), target.as_ref());
                }
                self.block_depth += 1;
                let source = entity.as_ref().and_then(|e| self.resolve(e));
                self.block_sources.push(source);
            }
            E::BlockEnd => {
                self.block_depth = self.block_depth.saturating_sub(1);
                self.block_sources.pop();
                if self.block_depth == 0 {
                    if let Some(action) = self.action.take() {
                        action.apply(&mut self.secrets);
                    }
                    self.peeked.clear();
                }
            }
            E::PlayerName { player_id, name } => self.bind_name(player_id, name),
            E::GameType(t) => {
                self.game_type = Some(t);
                // Battlegrounds never shows your hand the way the tracker usually finds
                // you; you're the player who isn't the account-less stand-in.
                if self.is_battlegrounds() && self.local_player.is_none() {
                    if let Some(bot) = self.no_account_player {
                        self.local_player = self.players.iter().map(|p| p.player_id).find(|&id| id != bot);
                    }
                }
            }
            E::FormatType(t) => self.format_type = Some(t),
            E::MulliganFor { name } => self.pending_choice_name = Some(name),
            E::ChoiceEntity { player_id } => {
                if let Some(name) = self.pending_choice_name.take() {
                    if name != UNKNOWN_PLAYER {
                        self.bind_name(player_id, name);
                    }
                }
            }
            E::Other => {}
        }
    }

    /// Called when the tag lines under an entity event are over.
    fn finish_entity_block(&mut self) {
        // Only our own draws and our mulligan hand are revealed while they sit in
        // HAND; the opponent's cards are revealed as they leave it. So the first
        // reveal that ends up in hand tells us which player we are. (The Coin can't
        // fool this: it is created with FULL_ENTITY, not revealed with SHOW_ENTITY.)
        //
        // A reconnect has no reveals to go on, but its dump creates our hand face up
        // and the opponent's face down, apart from cards we gave them (which have a
        // creator tag). So a known, non-generated card in hand is ours.
        let reconnect_dump = self.reconnected && !self.setup_done;
        if self.local_player.is_none() && (self.current_is_reveal || reconnect_dump) {
            if let Some(e) = self.current.and_then(|id| self.entities.get(&id)) {
                let ours = e.zone() == "HAND"
                    && e.card_id.is_some()
                    && (self.current_is_reveal || !e.generated_at_birth);
                if ours {
                    self.local_player = e.controller();
                }
            }
        }
        self.current = None;
        self.current_is_reveal = false;
        self.current_is_birth = false;
    }

    /// A top-level action starts: note plays and attacks, and what they'd trigger.
    fn begin_action(&mut self, kind: &str, entity: Option<&EntityRef>, target: Option<&EntityRef>) {
        let source = entity.and_then(|e| self.resolve(e));
        let target = target.and_then(|t| self.resolve(t));
        let mut action = Action {
            secrets_at_start: self.secrets.iter().map(|s| s.entity).collect(),
            // With no room on their board, secrets that summon can't go off.
            enemy_board_full: self.opponent_id().is_some_and(|opp| self.minions(opp).count() >= 7),
            ..Action::default()
        };
        let ours = |game: &Game, id: u32| {
            game.local_player.is_some() && game.entities.get(&id).and_then(Entity::controller) == game.local_player
        };
        let card_type = |game: &Game, id: u32| game.entities.get(&id).map_or("", |e| e.card_type()).to_string();

        match (kind, source) {
            ("PLAY", Some(src)) => {
                let player = self.entities.get(&src).and_then(Entity::controller);
                if let Some(player) = player {
                    self.events.push(Event::Played { turn: self.turn, player, entity: src, target });
                }
                let turn = self.turn;
                self.entity_mut(src).played_turn = Some(turn);
                if ours(self, src) {
                    match card_type(self, src).as_str() {
                        "MINION" => action.triggers.push(Trigger::MinionPlayed),
                        "SPELL" => {
                            action.triggers.push(Trigger::SpellCast);
                            if target.is_some_and(|t| card_type(self, t) == "MINION") {
                                action.triggers.push(Trigger::SpellOnMinion);
                            }
                        }
                        "HERO_POWER" => action.triggers.push(Trigger::HeroPower),
                        _ => {}
                    }
                }
            }
            ("ATTACK", Some(attacker)) => {
                if let Some(defender) = target {
                    self.events.push(Event::Attack { turn: self.turn, attacker, defender });
                    if ours(self, attacker) {
                        let by_minion = card_type(self, attacker) == "MINION";
                        action.triggers.push(Trigger::AnyAttack);
                        if by_minion {
                            action.triggers.push(Trigger::MinionAttacks);
                        }
                        if card_type(self, defender) == "HERO" {
                            action.triggers.push(Trigger::HeroAttacked);
                            if by_minion {
                                action.triggers.push(Trigger::MinionAttacksHero);
                            }
                        } else {
                            action.triggers.push(Trigger::MinionAttacked);
                        }
                    }
                }
            }
            _ => {}
        }
        self.action = Some(action);
    }

    fn entity_mut(&mut self, id: u32) -> &mut Entity {
        self.entities.entry(id).or_default()
    }

    /// A line of the game as it's shown on screen (PowerTaskList): cards move there.
    pub fn apply_shown(&mut self, event: PowerEvent) {
        use PowerEvent as E;
        self.shown_time = self.time;
        match event {
            E::FullEntity { id, .. } => self.shown_current = Some(id),
            E::ShowEntity { entity, .. } | E::ChangeEntity { entity, .. } | E::UpdateEntity { entity, .. } => {
                self.shown_current = self.peek(&entity);
            }
            E::Tag { tag, value } => {
                if let Some(id) = self.shown_current {
                    self.set_shown(id, &tag, &value);
                }
            }
            E::TagChange { entity, tag, value } | E::HideEntity { entity, tag, value } => {
                self.shown_current = None;
                if let Some(id) = self.peek(&entity) {
                    self.set_shown(id, &tag, &value);
                }
            }
            _ => self.shown_current = None,
        }
    }

    fn set_shown(&mut self, id: u32, tag: &str, value: &str) {
        if !matches!(tag, "ZONE" | "ZONE_POSITION") {
            return;
        }
        let game = self.entities.get(&id).map(|e| (e.tag("ZONE").unwrap_or_default().to_string(), e.int_tag("ZONE_POSITION")));
        let Some(spot) = self.shown.get_mut(&id) else { return };
        if tag == "ZONE" {
            spot.0 = value.to_string();
        } else {
            spot.1 = value.parse().unwrap_or(0);
        }
        // Caught up: the game's own record holds again.
        if game.as_ref() == Some(spot) {
            self.shown.remove(&id);
        }
    }

    /// The player's cards in hand as shown on screen, left to right. Falls back to
    /// the game's own record when no on-screen lines have come for a while.
    pub fn shown_hand(&self, player_id: u32) -> Vec<(u32, &Entity)> {
        if self.time - self.shown_time > 20.0 {
            return self.hand(player_id);
        }
        self.shown_zone(player_id, "HAND", |e| e.card_type() != "ENCHANTMENT")
    }

    /// The player's minions on the board as shown on screen, left to right.
    pub fn shown_board(&self, player_id: u32) -> Vec<(u32, &Entity)> {
        let minion = |e: &Entity| e.card_type() == "MINION";
        if self.time - self.shown_time > 20.0 {
            let mut board: Vec<_> = self.entities.iter().filter(|(_, e)| e.controller() == Some(player_id) && e.zone() == "PLAY" && minion(e)).map(|(&id, e)| (id, e)).collect();
            board.sort_by_key(|(id, e)| (e.int_tag("ZONE_POSITION"), *id));
            return board;
        }
        self.shown_zone(player_id, "PLAY", minion)
    }

    /// The player's weapon as shown on screen.
    pub fn shown_weapon(&self, player_id: u32) -> Option<(u32, &Entity)> {
        self.shown_zone(player_id, "PLAY", |e| e.card_type() == "WEAPON").into_iter().next()
    }

    /// The player's cards in `zone` on screen (where the screen still shows them, for
    /// those it hasn't caught up on), in order.
    fn shown_zone(&self, player_id: u32, zone: &str, keep: impl Fn(&Entity) -> bool) -> Vec<(u32, &Entity)> {
        let spot = |id: u32, e: &Entity| {
            self.shown.get(&id).map_or_else(|| (e.tag("ZONE").unwrap_or_default().to_string(), e.int_tag("ZONE_POSITION")), Clone::clone)
        };
        let mut cards: Vec<_> = self
            .entities
            .iter()
            .filter(|(_, e)| e.controller() == Some(player_id) && keep(e))
            .map(|(&id, e)| (spot(id, e), id, e))
            .filter(|((z, _), _, _)| z == zone)
            .collect();
        cards.sort_by_key(|((_, pos), id, _)| (*pos, *id));
        cards.into_iter().map(|(_, id, e)| (id, e)).collect()
    }

    /// Like `resolve`, without learning anything from the reference.
    fn peek(&self, r: &EntityRef) -> Option<u32> {
        match r {
            EntityRef::Id(id) => Some(*id),
            EntityRef::Game => (self.game_entity_id != 0).then_some(self.game_entity_id),
            EntityRef::Name(name) => self.players.iter().find(|p| p.name.as_deref() == Some(name)).map(|p| p.entity_id),
        }
    }

    fn resolve(&mut self, r: &EntityRef) -> Option<u32> {
        match r {
            EntityRef::Id(id) => Some(*id),
            EntityRef::Game => (self.game_entity_id != 0).then_some(self.game_entity_id),
            EntityRef::Name(name) => {
                if let Some(p) = self.players.iter().find(|p| p.name.as_deref() == Some(name)) {
                    return Some(p.entity_id);
                }
                // A name we haven't seen: it belongs to the one player we don't have a name for yet.
                let mut unknown = self.players.iter_mut().filter(|p| !p.name_known());
                let p = unknown.next()?;
                if unknown.next().is_some() {
                    return None;
                }
                p.name = Some(name.clone());
                Some(p.entity_id)
            }
        }
    }

    fn bind_name(&mut self, player_id: u32, name: String) {
        if name != UNKNOWN_PLAYER {
            for p in self.players.iter_mut().filter(|p| p.player_id != player_id) {
                if p.name.as_deref() == Some(name.as_str()) {
                    p.name = None;
                }
            }
        }
        if let Some(p) = self.players.iter_mut().find(|p| p.player_id == player_id) {
            if !(p.name_known() && name == UNKNOWN_PLAYER) {
                p.name = Some(name);
            }
        }
    }

    /// `at_birth`: the tag comes with the entity's creation or first reveal.
    fn set_tag(&mut self, id: u32, tag: &str, value: &str, at_birth: bool) {
        let is_game = id == self.game_entity_id;
        let player_id = self.players.iter().find(|p| p.entity_id == id).map(|p| p.player_id);
        // Cards dealt before the first turn count as turn 0, the starting hand.
        let turn = if self.play_started { self.turn } else { 0 };
        let dealing = !self.play_started;
        let in_mulligan = !self.play_started && self.setup_done;
        // Once play has begun, the screen lags the game: keep where it still shows a
        // card the game is moving (nowhere, for a card just made), until it catches up.
        // (Not for the cards a reconnect rebuilds: they're shown as they are.)
        let is_card = id != self.game_entity_id && !self.players.iter().any(|p| p.entity_id == id);
        // Every card coming into play takes the next number (HDT's board entry order).
        if is_card && tag == "ZONE" && value == "PLAY" && self.entities.get(&id).and_then(|e| e.tag("ZONE")) != Some("PLAY") {
            self.next_board_order += 1;
            let order = self.next_board_order;
            self.entity_mut(id).board_order = Some(order);
        }
        if is_card && matches!(tag, "ZONE" | "ZONE_POSITION") && self.play_started && !self.shown.contains_key(&id) && !(at_birth && self.reconnected) {
            let before = self.entities.get(&id).and_then(|e| Some((e.tag("ZONE")?.to_string(), e.int_tag("ZONE_POSITION"))));
            self.shown.insert(id, before.unwrap_or_default());
        }
        // A card's effect running (not the game's or a player's, like the turn's draw).
        let effect_source = self
            .block_sources
            .iter()
            .rev()
            .flatten()
            .copied()
            .find(|&s| s != self.game_entity_id && !self.players.iter().any(|p| p.entity_id == s))
            .filter(|_| self.play_started);
        let e = self.entity_mut(id);
        let mut zone_change = None;
        let mut damage_taken = false;
        // (owner, amount): a hero in play taking damage.
        let mut hero_hurt = None;
        match tag {
            "ZONE" => {
                let old = e.tag("ZONE").map(str::to_string);
                e.initial_zone.get_or_insert_with(|| value.to_string());
                // The game sometimes repeats a card's zone; only a move into the hand counts.
                if value == "HAND" && old.as_deref() != Some("HAND") {
                    e.was_in_hand = true;
                    e.entered_hand_turn = Some(turn);
                    e.in_opening_hand |= dealing;
                    if matches!(old.as_deref(), Some("PLAY" | "GRAVEYARD" | "SECRET")) {
                        e.returned = true;
                    }
                    if old.as_deref() == Some("DECK") {
                        e.drawn_by = effect_source.filter(|&s| s != id);
                    }
                }
                if value == "DECK" && old.as_deref() == Some("HAND") && in_mulligan {
                    e.mulliganed = true;
                }
                // Played cards go through PLAY (or SECRET) first, and get `played_turn`.
                if value == "GRAVEYARD" && old.as_deref() == Some("HAND") && e.played_turn.is_none() {
                    e.discarded = true;
                }
                if old.as_deref() != Some(value) {
                    zone_change = Some(old);
                }
            }
            "CONTROLLER" => {
                if e.initial_controller.is_none() {
                    e.initial_controller = value.parse().ok();
                }
            }
            "CREATOR" | "DISPLAYED_CREATOR" => {
                if at_birth {
                    e.generated_at_birth = true;
                } else if e.zone() == "DECK" {
                    e.replaced_in_deck = true;
                }
            }
            "DAMAGE" => {
                let more = value.parse::<i64>().unwrap_or(0) - e.int_tag("DAMAGE");
                damage_taken = more > 0;
                if more > 0 && !at_birth && e.card_type() == "HERO" && e.zone() == "PLAY" {
                    hero_hurt = e.controller().map(|c| (c, more));
                }
            }
            _ => {}
        }
        e.tags.insert(tag.to_string(), value.to_string());

        if tag == "COPIED_FROM_ENTITY_ID" {
            if let Ok(src) = value.parse::<u32>() {
                let copy = self.entities.get(&id).and_then(|c| c.card_id.clone());
                let from_deck = self.entities.get(&src).is_some_and(|s| s.zone() == "DECK");
                if from_deck && !self.peeked.iter().any(|(p, _)| *p == src) {
                    self.peeked.push((src, copy));
                }
            }
        }
        if let Some(old) = zone_change {
            self.events.push(Event::Moved {
                turn: self.turn,
                entity: id,
                from: old.clone().unwrap_or_default(),
                to: value.to_string(),
                setup: !self.play_started,
            });
            self.on_zone_change(id, old.as_deref(), value);
        }
        if let Some((owner, more)) = hero_hurt.filter(|(c, _)| self.play_started && self.current_player == Some(*c)) {
            if let Some(total) = self.self_damage.get_mut(owner as usize) {
                *total += more;
            }
        }
        // Secrets only go off on their owner's opponent's turn, i.e. ours.
        if damage_taken && self.is_enemy_hero(id) && self.our_turn() {
            if let Some(action) = &mut self.action {
                action.triggers.push(Trigger::HeroDamaged);
            }
        }
        if let Some(pid) = player_id {
            match (tag, value) {
                ("CURRENT_PLAYER", "1") => self.start_turn_of(pid),
                ("FIRST_PLAYER", "1") => self.first_player = Some(pid),
                ("PLAYSTATE", "CONCEDED") => self.conceded.push(pid),
                _ => {}
            }
        }
        if is_game {
            match (tag, value) {
                ("TURN", v) => {
                    self.turn = v.parse().unwrap_or(self.turn);
                    // A new game is created without a turn and has it set to 1 during
                    // setup; a reconnect dump creates the game entity with its turn.
                    if at_birth && self.turn > 0 {
                        self.reconnected = true;
                        self.play_started = true;
                    }
                }
                ("STEP", v) => {
                    self.step = v.to_string();
                    if v == "BEGIN_MULLIGAN" {
                        self.mulligan_begun = true;
                    }
                    if v == "MAIN_READY" {
                        self.play_started = true;
                    }
                }
                ("STATE", "COMPLETE") => {
                    self.complete = true;
                    self.end_time = Some(self.time);
                    self.stop_clock();
                }
                _ => {}
            }
        }
    }

    fn on_zone_change(&mut self, id: u32, old: Option<&str>, new: &str) {
        let Some(e) = self.entities.get(&id) else { return };
        let controller = e.controller();
        let enemy = self.local_player.is_some() && controller.is_some() && controller != self.local_player;
        let hidden_secret = new == "SECRET"
            && e.card_id.is_none()
            && e.tag("QUEST").is_none()
            && e.tag("SIDEQUEST").is_none();
        let minion_died = old == Some("PLAY") && new == "GRAVEYARD" && e.card_type() == "MINION";

        if old == Some("DECK") {
            for list in self.deck_top.iter_mut().chain(self.deck_bottom.iter_mut()) {
                list.retain(|(x, _)| *x != id);
            }
        }
        if old == Some("DECK") && new == "HAND" {
            if let Some(slot) = controller.and_then(|c| self.last_drawn.get_mut(c as usize)) {
                *slot = Some(id);
            }
            // The opening hands are dealt before the mulligan begins, so a card drawn
            // during it replaces one sent back. (Hearthstone draws each replacement just
            // before the card it replaces goes back.)
            if self.in_mulligan() {
                self.entity_mut(id).mulligan_replacement = true;
            }
        }
        if enemy && hidden_secret && !self.secrets.iter().any(|s| s.entity == id) {
            self.secrets.push(HiddenSecret { entity: id, ..HiddenSecret::default() });
        }
        if old == Some("SECRET") {
            self.secrets.retain(|s| s.entity != id);
            if enemy {
                if let Some(action) = &mut self.action {
                    action.secret_revealed = true;
                }
            }
        }
        if enemy && minion_died && self.our_turn() {
            if let Some(action) = &mut self.action {
                action.triggers.push(Trigger::FriendlyMinionDies);
            }
        }
    }

    /// A deck card revealed where it sits, after the same action copied it: Dredge
    /// showing us the card it moved from the bottom of the deck to the top. The other
    /// cards it looked at stay at the bottom. Only for our own deck: Hearthstone
    /// doesn't show you what the opponent dredged.
    fn check_dredge(&mut self, id: u32, card_id: &str) {
        if card_id.is_empty() || !self.peeked.iter().any(|(p, _)| *p == id) {
            return;
        }
        let Some(e) = self.entities.get(&id) else { return };
        let Some(player) = e.controller().filter(|p| Some(*p) == self.local_player) else { return };
        if e.zone() != "DECK" {
            return;
        }
        let others: Vec<(u32, String)> =
            self.peeked.iter().filter(|(x, _)| *x != id).filter_map(|(x, c)| Some((*x, c.clone()?))).collect();
        let p = player as usize;
        if let (Some(top), Some(bottom)) = (self.deck_top.get_mut(p), self.deck_bottom.get_mut(p)) {
            top.retain(|(x, _)| *x != id);
            top.insert(0, (id, card_id.to_string()));
            bottom.retain(|(x, _)| *x != id && others.iter().all(|(o, _)| o != x));
            bottom.extend(others);
        }
    }

    /// It's the local player's turn.
    fn our_turn(&self) -> bool {
        self.local_player.is_some() && self.current_player == self.local_player
    }

    fn is_enemy_hero(&self, id: u32) -> bool {
        self.opponent_id()
            .and_then(|opp| self.player(opp))
            .and_then(|p| self.entities.get(&p.entity_id))
            .and_then(|p| p.tag("HERO_ENTITY"))
            .and_then(|h| h.parse::<u32>().ok())
            == Some(id)
    }

    fn start_turn_of(&mut self, player_id: u32) {
        self.stop_clock();
        self.current_player = Some(player_id);
        self.turn_start = Some(self.time);
    }

    /// Adds the running turn to its player's total.
    fn stop_clock(&mut self) {
        if let (Some(p), Some(start)) = (self.current_player, self.turn_start.take()) {
            if let Some(used) = self.time_used.get_mut(p as usize) {
                *used += (self.time - start).max(0.0);
            }
        }
    }

    // ---- queries -------------------------------------------------------------

    pub fn player(&self, player_id: u32) -> Option<&Player> {
        self.players.iter().find(|p| p.player_id == player_id)
    }

    pub fn player_entity(&self, player_id: u32) -> Option<&Entity> {
        self.entities.get(&self.player(player_id)?.entity_id)
    }

    pub fn opponent_id(&self) -> Option<u32> {
        let local = self.local_player?;
        self.players.iter().map(|p| p.player_id).find(|&id| id != local)
    }

    pub fn zone_count(&self, player_id: u32, zone: &str) -> usize {
        self.entities
            .values()
            .filter(|e| e.controller() == Some(player_id) && e.zone() == zone)
            .filter(|e| e.card_type() != "ENCHANTMENT")
            .count()
    }

    /// The player's cards in hand, left to right.
    pub fn hand(&self, player_id: u32) -> Vec<(u32, &Entity)> {
        let mut hand: Vec<_> = self
            .entities
            .iter()
            .filter(|(_, e)| e.controller() == Some(player_id) && e.zone() == "HAND")
            .filter(|(_, e)| e.card_type() != "ENCHANTMENT")
            .map(|(&id, e)| (id, e))
            .collect();
        hand.sort_by_key(|(id, e)| (e.int_tag("ZONE_POSITION"), *id));
        hand
    }

    pub fn minions(&self, player_id: u32) -> impl Iterator<Item = &Entity> {
        self.entities
            .values()
            .filter(move |e| e.controller() == Some(player_id) && e.zone() == "PLAY" && e.card_type() == "MINION")
    }

    pub fn hero(&self, player_id: u32) -> Option<&Entity> {
        let hero_id: u32 = self.player_entity(player_id)?.tag("HERO_ENTITY")?.parse().ok()?;
        self.entities.get(&hero_id)
    }

    /// Card ID of the player's current hero.
    pub fn hero_card(&self, player_id: u32) -> Option<&str> {
        self.hero(player_id)?.card_id.as_deref()
    }

    /// A number the game keeps on the player (CORPSES, FATIGUE, ...).
    pub fn player_tag(&self, player_id: u32, tag: &str) -> i64 {
        self.player_entity(player_id).map_or(0, |e| e.int_tag(tag))
    }

    /// Between the opening hands being dealt and the first turn.
    pub fn in_mulligan(&self) -> bool {
        self.mulligan_begun && !self.play_started
    }

    /// A player's opening hand from their deck (not The Coin), by card ID: what the
    /// mulligan offered, what of it they kept, and what they drew in place of the rest.
    /// Empty when the deal wasn't seen (a reconnect).
    pub fn opening_hand(&self, player_id: u32) -> OpeningHand {
        let mut cards: Vec<(&u32, &Entity)> = self
            .entities
            .iter()
            .filter(|(_, e)| e.in_opening_hand && e.initial_controller == Some(player_id))
            .filter(|(_, e)| e.is_starting_deck_card() && !e.is_coin())
            .collect();
        cards.sort_by_key(|(id, _)| **id);
        let mut hand = OpeningHand::default();
        for (_, e) in cards {
            let Some(card) = e.deck_card_id().filter(|c| !c.is_empty()).map(str::to_string) else { continue };
            if e.mulligan_replacement {
                hand.drawn.push(card);
            } else {
                if !e.mulliganed {
                    hand.kept.push(card.clone());
                }
                hand.offered.push(card);
            }
        }
        hand
    }

    /// Damage the player's board could deal: minions that can attack, plus the hero.
    pub fn board_attack(&self, player_id: u32) -> i64 {
        let minions: i64 = self
            .minions(player_id)
            .filter(|m| ["FROZEN", "CANT_ATTACK", "DORMANT", "UNTOUCHABLE"].iter().all(|t| m.int_tag(t) == 0))
            .map(|m| {
                let swings = if m.int_tag("MEGA_WINDFURY") != 0 {
                    4
                } else if m.int_tag("WINDFURY") != 0 {
                    2
                } else {
                    1
                };
                m.int_tag("ATK").max(0) * swings
            })
            .sum();
        let hero = self.hero(player_id).filter(|h| h.int_tag("FROZEN") == 0).map_or(0, |h| h.int_tag("ATK").max(0));
        minions + hero
    }

    /// WON / LOST / TIED for the local player, once the game is decided.
    pub fn result(&self) -> Option<&str> {
        let p = self.player(self.local_player?)?;
        let state = self.entities.get(&p.entity_id)?.tag("PLAYSTATE")?;
        matches!(state, "WON" | "LOST" | "TIED").then_some(state)
    }

    /// Your turns so far (Hearthstone counts both players' turns).
    pub fn player_turns(&self) -> u32 {
        self.turn.div_ceil(2)
    }

    /// Remembers the board of the opponent you're fighting: their hero and minions
    /// in play (in combat they belong to a stand-in player, not the opponent's own).
    /// A player's board on screen, left to right.
    fn bg_minions_of(&self, player: u32) -> Vec<BgMinion> {
        let mut minions: Vec<&Entity> = self.entities.values().filter(|e| e.zone() == "PLAY" && e.card_type() == "MINION" && e.controller() == Some(player)).collect();
        minions.sort_by_key(|e| e.int_tag("ZONE_POSITION"));
        let flag = |e: &Entity, tag: &str| e.int_tag(tag) > 0;
        minions
            .into_iter()
            .map(|e| BgMinion {
                card_id: e.card_id.clone().unwrap_or_default(),
                attack: e.int_tag("ATK"),
                health: e.int_tag("HEALTH") - e.int_tag("DAMAGE"),
                golden: flag(e, "PREMIUM"),
                taunt: flag(e, "TAUNT"),
                divine_shield: flag(e, "DIVINE_SHIELD"),
                reborn: flag(e, "REBORN"),
                venomous: flag(e, "VENOMOUS") || flag(e, "POISONOUS"),
                windfury: flag(e, "WINDFURY"),
                poisonous: flag(e, "POISONOUS"),
                mega_windfury: flag(e, "MEGA_WINDFURY"),
            })
            .collect()
    }

    fn remember_bg_board(&mut self, attacker: Option<u32>) {
        let Some(me) = self.local_player else { return };
        let Some((theirs, hero)) = self
            .entities
            .values()
            .find(|e| e.zone() == "PLAY" && e.card_type() == "HERO" && e.controller().is_some_and(|c| c != me))
            .and_then(|e| Some((e.controller()?, e.card_id.clone()?)))
        else {
            return;
        };
        let minions = self.bg_minions_of(theirs);
        self.bg_boards.insert(hero, BgBoard { turn: self.turn, minions });
        let hero_of = |p: u32| self.entities.values().find(|e| e.zone() == "PLAY" && e.card_type() == "HERO" && e.controller() == Some(p));
        let health = |p: u32| hero_of(p).map_or(0, |h| h.int_tag("HEALTH") - h.int_tag("DAMAGE") + h.int_tag("ARMOR"));
        let tier = |p: u32| hero_of(p).map(|h| h.int_tag("PLAYER_TECH_LEVEL")).filter(|&t| t > 0).unwrap_or_else(|| self.player_tag(p, "PLAYER_TECH_LEVEL"));
        self.bg_combat = Some(BgCombat {
            turn: self.turn,
            mine: self.bg_minions_of(me),
            theirs: self.bg_minions_of(theirs),
            my_tier: tier(me).max(1),
            their_tier: tier(theirs).max(1),
            i_attack_first: attacker == Some(me),
            my_health: health(me),
            their_health: health(theirs),
            my_side: self.bg_side(me),
            their_side: self.bg_side(theirs),
        });
    }

    /// A player's Deity and "this game" counters, from the hidden entities that keep
    /// them (each combat makes new copies for the opponent: the latest counts).
    fn bg_side(&self, player: u32) -> BgSide {
        let latest = |card: &str| {
            self.entities
                .iter()
                .filter(|(_, e)| e.card_id.as_deref() == Some(card) && e.controller() == Some(player) && !matches!(e.zone(), "REMOVEDFROMGAME" | "GRAVEYARD"))
                .max_by_key(|(id, _)| **id)
                .map(|(_, e)| e)
        };
        let deity = latest("BG_OldGod").and_then(|e| {
            let (dbf, left) = (e.int_tag("BACON_EVOLUTION_CARD_ID"), e.int_tag("TAG_SCRIPT_DATA_NUM_1"));
            // Awake already, or none.
            if dbf <= 0 || left <= 0 {
                return None;
            }
            let stat = |overwrite: &str, script: &str, player_tag: &str| [e.int_tag(overwrite), e.int_tag(script), self.player_tag(player, player_tag)].into_iter().find(|&v| v > 0).unwrap_or(1);
            Some(BgDeity {
                dbf_id: dbf as u32,
                attack: stat("BACON_EVOLUTION_CARD_OVERWRITE_ATK", "TAG_SCRIPT_DATA_NUM_2", "BACON_OLD_GOD_ATTACK"),
                health: stat("BACON_EVOLUTION_CARD_OVERWRITE_HEALTH", "TAG_SCRIPT_DATA_NUM_3", "BACON_OLD_GOD_HEALTH"),
                left,
            })
        });
        let count = |card: &str| latest(card).map_or(0, |e| e.int_tag("TAG_SCRIPT_DATA_NUM_1"));
        BgSide { deity, undead_attack: count("BG25_011pe"), knights_dead: count("BG25_008pe") }
    }

    /// Battlegrounds' leaderboard: (place, hero card, the hero's entity), one per
    /// player, from the heroes that carry a place.
    pub fn bg_leaderboard(&self) -> Vec<(i64, String, &Entity)> {
        let mut by_hero: HashMap<&str, (u32, &Entity)> = HashMap::new();
        for (&id, e) in &self.entities {
            if e.card_type() != "HERO" || e.int_tag("PLAYER_LEADERBOARD_PLACE") <= 0 {
                continue;
            }
            let Some(card) = e.card_id.as_deref() else { continue };
            // The latest copy of each hero has the current place.
            if by_hero.get(card).is_none_or(|(seen, _)| id > *seen) {
                by_hero.insert(card, (id, e));
            }
        }
        let mut out: Vec<_> = by_hero.into_iter().map(|(card, (_, e))| (e.int_tag("PLAYER_LEADERBOARD_PLACE"), card.to_string(), e)).collect();
        out.sort_by_key(|(place, ..)| *place);
        out
    }

    pub fn is_battlegrounds(&self) -> bool {
        self.game_type.as_deref().is_some_and(|t| t.contains("BATTLEGROUNDS"))
    }

    /// Modes without decks to track.
    pub fn is_unsupported_mode(&self) -> bool {
        self.game_type
            .as_deref()
            .is_some_and(|t| t.contains("BATTLEGROUNDS") || t.contains("MERCENARIES"))
    }
}

fn reveal(e: &mut Entity, card_id: String) {
    if card_id.is_empty() {
        return;
    }
    if e.orig_card_id.is_none() {
        e.orig_card_id = Some(card_id.clone());
    }
    e.card_id = Some(card_id);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::power::parse_line;

    fn run(log: &str) -> Game {
        let mut g = Game::default();
        for line in log.lines() {
            if let Some(ev) = parse_line(line.trim_start()) {
                g.apply(ev);
            }
        }
        g
    }

    const PREFIX: &str = "D 00:00:00.0000000 GameState.DebugPrintPower() - ";

    fn log(lines: &[&str]) -> String {
        lines.iter().map(|l| format!("{PREFIX}{l}\n")).collect()
    }

    #[test]
    fn identifies_local_player_and_tracks_draws() {
        let g = run(&log(&[
            "CREATE_GAME",
            "    GameEntity EntityID=1",
            "    Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=1]",
            "    Player EntityID=3 PlayerID=2 GameAccountId=[hi=1 lo=2]",
            // opponent deck card
            "    FULL_ENTITY - Creating ID=4 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=1",
            // our deck card
            "    FULL_ENTITY - Creating ID=5 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=2",
            // opponent's coin is created face up in hand: must not make them "local"
            "    FULL_ENTITY - Creating ID=6 CardID=GAME_005",
            "        tag=ZONE value=HAND",
            "        tag=CONTROLLER value=1",
            "BLOCK_START BlockType=TRIGGER Entity=GameEntity",
            "    TAG_CHANGE Entity=4 tag=ZONE value=HAND",
            "    SHOW_ENTITY - Updating Entity=[entityName=UNKNOWN ENTITY [cardType=INVALID] id=5 zone=DECK zonePos=0 cardId= player=2] CardID=CS2_029",
            "        tag=CONTROLLER value=2",
            "        tag=ZONE value=HAND",
            "BLOCK_END",
            // opponent plays their card: revealed as it moves from hand to play
            "SHOW_ENTITY - Updating Entity=[entityName=UNKNOWN ENTITY [cardType=INVALID] id=4 zone=HAND zonePos=1 cardId= player=1] CardID=EX1_001",
            "    tag=ZONE value=PLAY",
        ]));
        assert_eq!(g.local_player, Some(2));
        assert_eq!(g.opponent_id(), Some(1));
        let ours = &g.entities[&5];
        assert!(ours.is_starting_deck_card());
        assert_eq!(ours.zone(), "HAND");
        let theirs = &g.entities[&4];
        assert!(theirs.is_starting_deck_card());
        assert_eq!(theirs.card_id.as_deref(), Some("EX1_001"));
        assert!(!g.entities[&6].is_starting_deck_card());
    }

    #[test]
    fn binds_late_opponent_name() {
        let mut text = log(&[
            "CREATE_GAME",
            "    GameEntity EntityID=1",
            "    Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=1]",
            "    Player EntityID=3 PlayerID=2 GameAccountId=[hi=1 lo=2]",
        ]);
        text += "D 00:00:00.0 GameState.DebugPrintGame() - PlayerID=1, PlayerName=UNKNOWN HUMAN PLAYER\n";
        text += "D 00:00:00.0 GameState.DebugPrintGame() - PlayerID=2, PlayerName=Me#1\n";
        text += &log(&["TAG_CHANGE Entity=Them#2 tag=PLAYSTATE value=WON"]);
        let g = run(&text);
        assert_eq!(g.player(1).unwrap().name.as_deref(), Some("Them#2"));
        assert_eq!(g.entities[&2].tag("PLAYSTATE"), Some("WON"));
    }

    /// Shaped like the dump Hearthstone sent when it reconnected to a game at turn 5.
    #[test]
    fn handles_reconnect_dump() {
        let g = run(&log(&[
            "CREATE_GAME",
            "    GameEntity EntityID=1",
            "        tag=TURN value=5",
            "    Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=1]",
            "    Player EntityID=3 PlayerID=2 GameAccountId=[hi=1 lo=2]",
            // still in our deck, face down
            "    FULL_ENTITY - Creating ID=4 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=1",
            // drawn before the disconnect: re-created straight into our hand
            "    FULL_ENTITY - Creating ID=5 CardID=CS2_029",
            "        tag=CONTROLLER value=1",
            "        tag=CARDTYPE value=SPELL",
            "        tag=ZONE value=HAND",
            // opponent's hand: face down
            "    FULL_ENTITY - Creating ID=6 CardID=",
            "        tag=ZONE value=HAND",
            "        tag=CONTROLLER value=2",
            // opponent's minion from their deck, on the board
            "    FULL_ENTITY - Creating ID=7 CardID=EX1_001",
            "        tag=CONTROLLER value=2",
            "        tag=CARDTYPE value=MINION",
            "        tag=ZONE value=PLAY",
            // the opponent's Coin, already played: generated, so not a deck card
            "    FULL_ENTITY - Creating ID=8 CardID=GAME_005",
            "        tag=CONTROLLER value=2",
            "        tag=CARDTYPE value=SPELL",
            "        tag=ZONE value=GRAVEYARD",
            "        tag=CREATOR value=1",
            "    FULL_ENTITY - Creating ID=9 CardID=HERO_01",
            "        tag=CONTROLLER value=1",
            "        tag=CARDTYPE value=HERO",
            "        tag=ZONE value=PLAY",
            "BLOCK_START BlockType=TRIGGER Entity=GameEntity",
            "BLOCK_END",
            // later the opponent plays the hidden card: it turns out to be generated
            "SHOW_ENTITY - Updating Entity=6 CardID=CS2_031",
            "    tag=CARDTYPE value=SPELL",
            "    tag=CREATOR value=7",
            "    tag=ZONE value=PLAY",
        ]));
        assert!(g.reconnected);
        assert_eq!(g.local_player, Some(1), "found from our face-up hand, no draw needed");
        let starting = |id: u32| g.entities[&id].is_starting_deck_card();
        assert!(starting(4) && starting(5) && starting(7));
        assert!(!starting(6), "revealed with a creator tag");
        assert!(!starting(8) && !starting(9));
    }

    /// Shaped like a real Dredge (Obsidiansmith): the bottom three cards are copied to
    /// the side for the choice, then the picked one is shown in the deck, hidden again,
    /// and is the next card drawn.
    #[test]
    fn dredge_puts_a_known_card_on_top() {
        let mut lines = vec![
            "CREATE_GAME",
            "    GameEntity EntityID=1",
            "    Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=1]",
            "    Player EntityID=3 PlayerID=2 GameAccountId=[hi=1 lo=2]",
        ];
        let deck = ["50", "52", "55", "61"].map(|id| format!("    FULL_ENTITY - Creating ID={id} CardID="));
        for l in &deck {
            lines.extend([l.as_str(), "        tag=ZONE value=DECK", "        tag=CONTROLLER value=2"]);
        }
        lines.extend([
            "BLOCK_START BlockType=TRIGGER Entity=GameEntity EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
            "    SHOW_ENTITY - Updating Entity=55 CardID=TSC_942",
            "        tag=ZONE value=HAND",
            "BLOCK_END",
            "BLOCK_START BlockType=PLAY Entity=55 EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
            "    TAG_CHANGE Entity=55 tag=ZONE value=PLAY",
            "    BLOCK_START BlockType=POWER Entity=55 EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
            "        FULL_ENTITY - Creating ID=118 CardID=TSC_660",
            "            tag=ZONE value=SETASIDE",
            "            tag=CREATOR value=55",
            "        TAG_CHANGE Entity=118 tag=COPIED_FROM_ENTITY_ID value=61",
            "        FULL_ENTITY - Creating ID=119 CardID=CATA_497",
            "            tag=ZONE value=SETASIDE",
            "            tag=CREATOR value=55",
            "        TAG_CHANGE Entity=119 tag=COPIED_FROM_ENTITY_ID value=52",
            "        FULL_ENTITY - Creating ID=120 CardID=TSC_911",
            "            tag=ZONE value=SETASIDE",
            "            tag=CREATOR value=55",
            "        TAG_CHANGE Entity=120 tag=COPIED_FROM_ENTITY_ID value=50",
            "    BLOCK_END",
            "TAG_CHANGE Entity=120 tag=ZONE value=GRAVEYARD",
            "SHOW_ENTITY - Updating Entity=[entityName=UNKNOWN ENTITY [cardType=INVALID] id=50 zone=DECK zonePos=0 cardId= player=2] CardID=TSC_911",
            "    tag=ZONE value=DECK",
            "HIDE_ENTITY - Entity=[entityName=UNKNOWN ENTITY [cardType=INVALID] id=50 zone=DECK zonePos=0 cardId= player=2] tag=ZONE value=DECK",
            "BLOCK_END",
        ]);
        let mut g = run(&log(&lines));
        assert_eq!(g.local_player, Some(2));
        assert_eq!(g.deck_top[2], vec![(50, "TSC_911".to_string())]);
        let mut bottom = g.deck_bottom[2].clone();
        bottom.sort();
        assert_eq!(bottom, vec![(52, "CATA_497".to_string()), (61, "TSC_660".to_string())]);

        for ev in log(&["TAG_CHANGE Entity=50 tag=ZONE value=HAND", "SHUFFLE_DECK PlayerID=2"]).lines().filter_map(parse_line) {
            g.apply(ev);
        }
        assert!(g.deck_top[2].is_empty(), "drawn, so no longer on top");
        assert!(g.deck_bottom[2].is_empty(), "the shuffle forgets the order");
    }

    /// Shaped like a real game vs the Innkeeper, who went second: their Coin is created
    /// face down, straight into their hand, before the mulligan. Their real cards are
    /// created in the deck and dealt.
    #[test]
    fn spots_the_opponents_face_down_coin() {
        let g = run(&log(&[
            "CREATE_GAME",
            "    GameEntity EntityID=1",
            "    Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=1]",
            "    Player EntityID=3 PlayerID=2 GameAccountId=[hi=1 lo=2]",
            "    FULL_ENTITY - Creating ID=60 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=2",
            "BLOCK_START BlockType=TRIGGER Entity=1 EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
            "    TAG_CHANGE Entity=2 tag=FIRST_PLAYER value=1",
            "    TAG_CHANGE Entity=60 tag=ZONE value=HAND",
            "    FULL_ENTITY - Creating ID=116 CardID=",
            "        tag=ZONE value=HAND",
            "        tag=CONTROLLER value=2",
            "        tag=ZONE_POSITION value=5",
            "    TAG_CHANGE Entity=1 tag=NEXT_STEP value=BEGIN_MULLIGAN",
            "BLOCK_END",
            "TAG_CHANGE Entity=GameEntity tag=STEP value=BEGIN_MULLIGAN",
            "TAG_CHANGE Entity=GameEntity tag=STEP value=MAIN_READY",
            // later in the game a card is made straight into their hand: not a coin
            "BLOCK_START BlockType=POWER Entity=60 EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
            "    FULL_ENTITY - Creating ID=130 CardID=",
            "        tag=ZONE value=HAND",
            "        tag=CONTROLLER value=2",
            "BLOCK_END",
        ]));
        assert!(g.entities[&116].is_coin());
        assert!(!g.entities[&60].is_coin(), "dealt from the deck");
        assert!(!g.entities[&130].is_coin(), "made after the mulligan");
    }

    #[test]
    fn discards_are_told_apart_from_plays() {
        let g = run(&log(&[
            "CREATE_GAME",
            "    GameEntity EntityID=1",
            "    Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=1]",
            "    FULL_ENTITY - Creating ID=4 CardID=CS2_029",
            "        tag=ZONE value=HAND",
            "        tag=CONTROLLER value=1",
            "    FULL_ENTITY - Creating ID=5 CardID=CS2_029",
            "        tag=ZONE value=HAND",
            "        tag=CONTROLLER value=1",
            // a spell played: hand -> play -> graveyard
            "BLOCK_START BlockType=PLAY Entity=4 EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
            "    TAG_CHANGE Entity=4 tag=ZONE value=PLAY",
            "    TAG_CHANGE Entity=4 tag=ZONE value=GRAVEYARD",
            "BLOCK_END",
            // discarded by a Warlock card: straight to the graveyard
            "BLOCK_START BlockType=POWER Entity=1 EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
            "    TAG_CHANGE Entity=5 tag=ZONE value=GRAVEYARD",
            "BLOCK_END",
        ]));
        assert!(!g.entities[&4].discarded);
        assert!(g.entities[&5].discarded);
    }

    /// The hand as shown on screen changes when Hearthstone shows it (PowerTaskList),
    /// not when the game says so, which can be seconds earlier.
    #[test]
    fn the_hand_on_screen_lags_the_game() {
        let mut g = run(&log(&[
            "CREATE_GAME",
            "    GameEntity EntityID=1",
            "    Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=1]",
            "    Player EntityID=3 PlayerID=2 GameAccountId=[hi=1 lo=2]",
            "    FULL_ENTITY - Creating ID=20 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=2",
            "    FULL_ENTITY - Creating ID=21 CardID=",
            "        tag=ZONE value=HAND",
            "        tag=ZONE_POSITION value=1",
            "        tag=CONTROLLER value=2",
            "TAG_CHANGE Entity=GameEntity tag=STEP value=MAIN_READY",
            // the game: they draw 20 and play 21
            "TAG_CHANGE Entity=20 tag=ZONE value=HAND",
            "TAG_CHANGE Entity=20 tag=ZONE_POSITION value=2",
            "SHOW_ENTITY - Updating Entity=21 CardID=CS2_023",
            "    tag=ZONE value=PLAY",
        ]));
        let shown = |g: &Game| g.shown_hand(2).into_iter().map(|(id, _)| id).collect::<Vec<_>>();
        assert_eq!(g.hand(2).iter().map(|(id, _)| *id).collect::<Vec<_>>(), vec![20], "the game");
        assert_eq!(shown(&g), vec![21], "the screen hasn't shown either yet");
        let screen = |l: &str| crate::power::parse_shown_line(&format!("D 00:00:01.0000000 PowerTaskList.DebugPrintPower() - {l}")).unwrap();
        g.apply_shown(screen("    TAG_CHANGE Entity=20 tag=ZONE value=HAND"));
        g.apply_shown(screen("    TAG_CHANGE Entity=20 tag=ZONE_POSITION value=2"));
        assert_eq!(shown(&g), vec![21, 20], "drawn");
        g.apply_shown(screen("SHOW_ENTITY - Updating Entity=21 CardID=CS2_023"));
        g.apply_shown(screen("    tag=ZONE value=PLAY"));
        assert_eq!(shown(&g), vec![20], "played");
        assert!(g.shown.is_empty(), "caught up: the game's record holds again");
    }

    /// Battlegrounds: you're the player with an account; each opponent's board is
    /// remembered as combat begins (before the first attack), by their hero.
    #[test]
    fn remembers_battlegrounds_boards() {
        let power = |l: &str| format!("D 00:00:00.0 GameState.DebugPrintPower() - {l}");
        let mut lines: Vec<String> = [
            "CREATE_GAME",
            "    GameEntity EntityID=1",
            "    Player EntityID=2 PlayerID=3 GameAccountId=[hi=5 lo=6]",
            "    Player EntityID=3 PlayerID=11 GameAccountId=[hi=0 lo=0]",
        ]
        .iter()
        .map(|l| power(l))
        .collect();
        lines.push("D 00:00:00.0 GameState.DebugPrintGame() - GameType=GT_BATTLEGROUNDS".into());
        lines.extend(
            [
                "FULL_ENTITY - Creating ID=50 CardID=HERO_A",
                "    tag=CARDTYPE value=HERO",
                "    tag=CONTROLLER value=3",
                "    tag=ZONE value=PLAY",
                "FULL_ENTITY - Creating ID=60 CardID=HERO_B",
                "    tag=CARDTYPE value=HERO",
                "    tag=CONTROLLER value=11",
                "    tag=ZONE value=PLAY",
                "FULL_ENTITY - Creating ID=61 CardID=MINION_X",
                "    tag=CARDTYPE value=MINION",
                "    tag=CONTROLLER value=11",
                "    tag=ZONE value=PLAY",
                "    tag=ZONE_POSITION value=1",
                "    tag=ATK value=3",
                "    tag=HEALTH value=4",
                "    tag=DAMAGE value=1",
                "    tag=PREMIUM value=1",
                "    tag=TAUNT value=1",
                "TAG_CHANGE Entity=GameEntity tag=TURN value=4",
                "BLOCK_START BlockType=ATTACK Entity=61 EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
                "    TAG_CHANGE Entity=61 tag=DAMAGE value=4",
                "BLOCK_END",
            ]
            .iter()
            .map(|l| power(l)),
        );
        let mut g = Game::default();
        for l in &lines {
            if let Some(ev) = parse_line(l) {
                g.apply(ev);
            }
        }
        assert_eq!(g.local_player, Some(3));
        let board = &g.bg_boards["HERO_B"];
        assert_eq!(board.turn, 4);
        assert_eq!(board.minions.len(), 1);
        let m = &board.minions[0];
        assert_eq!((m.card_id.as_str(), m.attack, m.health, m.golden, m.taunt), ("MINION_X", 3, 3, true, true), "as combat began, not after");
        assert!(!g.bg_boards.contains_key("HERO_A"), "not your own");
    }

    /// HDT's "drawn by": a card's effect drawing from the deck, not the turn's draw.
    #[test]
    fn remembers_which_card_drew_a_card() {
        let g = run(&log(&[
            "CREATE_GAME",
            "    GameEntity EntityID=1",
            "    Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=1]",
            "    Player EntityID=3 PlayerID=2 GameAccountId=[hi=1 lo=2]",
            "    FULL_ENTITY - Creating ID=10 CardID=CS2_023",
            "        tag=ZONE value=HAND",
            "        tag=CONTROLLER value=2",
            "    FULL_ENTITY - Creating ID=11 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=2",
            "    FULL_ENTITY - Creating ID=12 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=2",
            "TAG_CHANGE Entity=GameEntity tag=STEP value=MAIN_READY",
            // the turn's draw
            "BLOCK_START BlockType=TRIGGER Entity=GameEntity EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
            "    TAG_CHANGE Entity=11 tag=ZONE value=HAND",
            "BLOCK_END",
            // Arcane Intellect draws one
            "BLOCK_START BlockType=PLAY Entity=10 EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
            "    TAG_CHANGE Entity=10 tag=ZONE value=PLAY",
            "    BLOCK_START BlockType=POWER Entity=10 EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
            "        TAG_CHANGE Entity=12 tag=ZONE value=HAND",
            "    BLOCK_END",
            "BLOCK_END",
        ]));
        assert_eq!(g.entities[&11].drawn_by, None, "the turn's draw");
        assert_eq!(g.entities[&12].drawn_by, Some(10));
    }

    /// Secrets only go off on their owner's opponent's turn: the enemy hurting their
    /// own hero on their own turn says nothing about Eye for an Eye.
    #[test]
    fn only_our_turn_judges_enemy_secrets() {
        let mut g = run(&log(&[
            "CREATE_GAME",
            "    GameEntity EntityID=1",
            "    Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=1]",
            "    Player EntityID=3 PlayerID=2 GameAccountId=[hi=1 lo=2]",
            "    FULL_ENTITY - Creating ID=4 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=2",
            "    FULL_ENTITY - Creating ID=10 CardID=HERO_04",
            "        tag=CONTROLLER value=1",
            "        tag=CARDTYPE value=HERO",
            "        tag=ZONE value=PLAY",
            "    TAG_CHANGE Entity=2 tag=HERO_ENTITY value=10",
            "BLOCK_START BlockType=TRIGGER Entity=GameEntity EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
            "    SHOW_ENTITY - Updating Entity=4 CardID=CS2_029",
            "        tag=ZONE value=HAND",
            "    FULL_ENTITY - Creating ID=11 CardID=",
            "        tag=CONTROLLER value=1",
            "        tag=ZONE value=HAND",
            "BLOCK_END",
            "TAG_CHANGE Entity=11 tag=ZONE value=SECRET",
            // the enemy's turn: they damage their own hero
            "TAG_CHANGE Entity=2 tag=CURRENT_PLAYER value=1",
            "BLOCK_START BlockType=POWER Entity=10 EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
            "    TAG_CHANGE Entity=10 tag=DAMAGE value=2",
            "BLOCK_END",
        ]));
        assert_eq!(g.local_player, Some(2));
        assert!(g.secrets[0].ruled_out.is_empty(), "{:?}", g.secrets[0]);
        // our turn: we damage their hero and the secret stays hidden
        for ev in log(&[
            "TAG_CHANGE Entity=2 tag=CURRENT_PLAYER value=0",
            "TAG_CHANGE Entity=3 tag=CURRENT_PLAYER value=1",
            "BLOCK_START BlockType=POWER Entity=4 EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
            "    TAG_CHANGE Entity=10 tag=DAMAGE value=5",
            "BLOCK_END",
        ])
        .lines()
        .filter_map(parse_line)
        {
            g.apply(ev);
        }
        assert!(g.secrets[0].ruled_out.contains(&Trigger::HeroDamaged));
    }

    #[test]
    fn spectator_mode_outlives_new_games() {
        let mut g = Game::default();
        g.apply(PowerEvent::Spectating(true));
        g.apply(PowerEvent::CreateGame);
        assert!(g.spectating);
        g.apply(PowerEvent::Spectating(false));
        g.apply(PowerEvent::CreateGame);
        assert!(!g.spectating);
    }

    /// Shaped like a real fresh game: the turn counter is set to 1 during setup (by
    /// entity number), then the opening hands are dealt, then the mulligan.
    #[test]
    fn fresh_game_opening_hand_and_mulligan() {
        let g = run(&log(&[
            "CREATE_GAME",
            "    GameEntity EntityID=1",
            "        tag=ZONE value=PLAY",
            "    Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=1]",
            "    Player EntityID=3 PlayerID=2 GameAccountId=[hi=1 lo=2]",
            "    FULL_ENTITY - Creating ID=4 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=2",
            "    FULL_ENTITY - Creating ID=5 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=2",
            "    FULL_ENTITY - Creating ID=6 CardID=",
            "        tag=ZONE value=DECK",
            "        tag=CONTROLLER value=2",
            "TAG_CHANGE Entity=1 tag=TURN value=1",
            "TAG_CHANGE Entity=4 tag=ZONE value=HAND",
            "TAG_CHANGE Entity=5 tag=ZONE value=HAND",
            "TAG_CHANGE Entity=GameEntity tag=STEP value=BEGIN_MULLIGAN",
            "BLOCK_START BlockType=TRIGGER Entity=GameEntity",
            // the opponent sends entity 5 back and gets entity 6 instead
            "    HIDE_ENTITY - Entity=[entityName=UNKNOWN ENTITY [cardType=INVALID] id=5 zone=HAND zonePos=2 cardId= player=2] tag=ZONE value=DECK",
            "    TAG_CHANGE Entity=6 tag=ZONE value=HAND",
            "BLOCK_END",
            "TAG_CHANGE Entity=GameEntity tag=STEP value=MAIN_READY",
            "TAG_CHANGE Entity=GameEntity tag=TURN value=3",
            "TAG_CHANGE Entity=5 tag=ZONE value=HAND",
        ]));
        assert!(!g.reconnected, "TURN=1 during setup is not a reconnect");
        assert!(g.entities[&4].is_starting_deck_card());
        assert_eq!(g.entities[&4].entered_hand_turn, Some(0), "opening hand");
        assert!(g.entities[&5].mulliganed);
        assert!(g.entities[&6].mulligan_replacement);
        assert_eq!(g.entities[&6].entered_hand_turn, Some(0));
        assert_eq!(g.entities[&5].entered_hand_turn, Some(3), "drawn again on turn 3");
    }

    /// Going second: four cards and The Coin. One is sent back and replaced; a kept card
    /// played and bounced back later is still one we kept.
    #[test]
    fn opening_hand_offered_kept_and_drawn() {
        let mut lines = vec![
            "CREATE_GAME",
            "    GameEntity EntityID=1",
            "    Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=1]",
            "    Player EntityID=3 PlayerID=2 GameAccountId=[hi=1 lo=2]",
        ];
        let deck: Vec<String> = (4..=9)
            .flat_map(|id| [format!("    FULL_ENTITY - Creating ID={id} CardID="), "        tag=ZONE value=DECK".into(), "        tag=CONTROLLER value=2".into()])
            .collect();
        lines.extend(deck.iter().map(String::as_str));
        let reveal = |id: u32, card: &str| {
            [
                format!("    SHOW_ENTITY - Updating Entity=[entityName=UNKNOWN ENTITY [cardType=INVALID] id={id} zone=DECK zonePos=0 cardId= player=2] CardID={card}"),
                "        tag=CONTROLLER value=2".to_string(),
                "        tag=ZONE value=HAND".to_string(),
            ]
        };
        let mut rest: Vec<String> = vec!["TAG_CHANGE Entity=1 tag=TURN value=1".into(), "BLOCK_START BlockType=TRIGGER Entity=GameEntity".into()];
        for (id, card) in [(4, "CS2_029"), (5, "EX1_001"), (6, "CS2_024"), (7, "CS2_023")] {
            rest.extend(reveal(id, card));
        }
        rest.extend([
            "    FULL_ENTITY - Creating ID=10 CardID=GAME_005".into(),
            "        tag=ZONE value=HAND".into(),
            "        tag=CONTROLLER value=2".into(),
            "BLOCK_END".into(),
            "TAG_CHANGE Entity=GameEntity tag=STEP value=BEGIN_MULLIGAN".into(),
            "BLOCK_START BlockType=TRIGGER Entity=GameEntity".into(),
        ]);
        // As Hearthstone does it: the replacement first, then the card sent back.
        rest.extend(reveal(8, "CS2_025"));
        rest.extend([
            "    TAG_CHANGE Entity=5 tag=ZONE value=DECK".into(),
            "BLOCK_END".into(),
            "TAG_CHANGE Entity=GameEntity tag=STEP value=MAIN_READY".into(),
            "TAG_CHANGE Entity=GameEntity tag=TURN value=2".into(),
            "TAG_CHANGE Entity=4 tag=ZONE value=PLAY".into(),
            "TAG_CHANGE Entity=4 tag=ZONE value=HAND".into(),
        ]);
        rest.extend(reveal(9, "CS2_026"));
        lines.extend(rest.iter().map(String::as_str));
        let g = run(&log(&lines));
        assert_eq!(g.local_player, Some(2));
        let hand = g.opening_hand(2);
        let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(hand.offered, ids(&["CS2_029", "EX1_001", "CS2_024", "CS2_023"]));
        assert_eq!(hand.kept, ids(&["CS2_029", "CS2_024", "CS2_023"]));
        assert_eq!(hand.drawn, ids(&["CS2_025"]));
        assert_eq!(g.opening_hand(1), OpeningHand::default(), "the opponent's cards aren't known");
    }
}


