//! Game state rebuilt from Power.log events: every entity with its latest tags.

use crate::power::{EntityRef, PowerEvent};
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
    pub initial_zone: Option<String>,
    pub initial_controller: Option<u32>,
    pub was_in_hand: bool,
}

impl Entity {
    pub fn tag(&self, tag: &str) -> Option<&str> {
        self.tags.get(tag).map(String::as_str)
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
    /// One of the cards the player queued with (as opposed to generated during the game).
    pub fn is_starting_deck_card(&self) -> bool {
        self.created_during_setup && self.initial_zone.as_deref() == Some("DECK")
    }
    pub fn deck_card_id(&self) -> Option<&str> {
        self.orig_card_id.as_deref().or(self.card_id.as_deref())
    }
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
    pub turn: u32,
    pub complete: bool,

    /// Entity that indented `tag=` lines apply to.
    current: Option<u32>,
    current_is_reveal: bool,
    setup_done: bool,
    pending_choice_name: Option<String>,
}

impl Game {
    pub fn apply(&mut self, ev: PowerEvent) {
        use PowerEvent as E;
        if !matches!(ev, E::Tag { .. }) {
            self.finish_entity_block();
        }
        match ev {
            E::CreateGame => {
                *self = Game { generation: self.generation + 1, active: true, ..Game::default() };
            }
            E::GameEntity { id } => {
                self.game_entity_id = id;
                self.entity_mut(id);
                self.current = Some(id);
            }
            E::Player { id, player_id } => {
                self.entity_mut(id);
                if !self.players.iter().any(|p| p.player_id == player_id) {
                    self.players.push(Player { entity_id: id, player_id, name: None });
                }
                self.current = Some(id);
            }
            E::FullEntity { id, card_id } => {
                let setup = !self.setup_done;
                let e = self.entity_mut(id);
                e.created_during_setup = setup;
                reveal(e, card_id);
                self.current = Some(id);
            }
            E::UpdateEntity { entity, card_id } => {
                if let Some(id) = self.resolve(&entity) {
                    reveal(self.entity_mut(id), card_id);
                    self.current = Some(id);
                }
            }
            E::ShowEntity { entity, card_id } => {
                if let Some(id) = self.resolve(&entity) {
                    reveal(self.entity_mut(id), card_id);
                    self.current = Some(id);
                    self.current_is_reveal = true;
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
                    self.set_tag(id, &tag, &value);
                }
            }
            E::Tag { tag, value } => {
                if let Some(id) = self.current {
                    self.set_tag(id, &tag, &value);
                }
            }
            E::BlockStart => self.setup_done = true,
            E::PlayerName { player_id, name } => self.bind_name(player_id, name),
            E::GameType(t) => self.game_type = Some(t),
            E::FormatType(t) => self.format_type = Some(t),
            E::MulliganFor { name } => self.pending_choice_name = Some(name),
            E::ChoiceEntity { player_id } => {
                if let Some(name) = self.pending_choice_name.take() {
                    if name != UNKNOWN_PLAYER {
                        self.bind_name(player_id, name);
                    }
                }
            }
            E::BlockEnd | E::Other => {}
        }
    }

    /// Called when the tag lines under an entity event are over.
    fn finish_entity_block(&mut self) {
        // Only our own draws and our mulligan hand are revealed while they sit in
        // HAND; the opponent's cards are revealed as they leave it. So the first
        // reveal that ends up in hand tells us which player we are. (The Coin can't
        // fool this: it is created with FULL_ENTITY, not revealed with SHOW_ENTITY.)
        if self.current_is_reveal && self.local_player.is_none() {
            if let Some(e) = self.current.and_then(|id| self.entities.get(&id)) {
                if e.zone() == "HAND" && e.card_id.is_some() {
                    self.local_player = e.controller();
                }
            }
        }
        self.current = None;
        self.current_is_reveal = false;
    }

    fn entity_mut(&mut self, id: u32) -> &mut Entity {
        self.entities.entry(id).or_default()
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

    fn set_tag(&mut self, id: u32, tag: &str, value: &str) {
        let is_game = id == self.game_entity_id;
        let e = self.entity_mut(id);
        match tag {
            "ZONE" => {
                e.initial_zone.get_or_insert_with(|| value.to_string());
                if value == "HAND" {
                    e.was_in_hand = true;
                }
            }
            "CONTROLLER" => {
                if e.initial_controller.is_none() {
                    e.initial_controller = value.parse().ok();
                }
            }
            _ => {}
        }
        e.tags.insert(tag.to_string(), value.to_string());
        if is_game {
            match (tag, value) {
                ("TURN", v) => self.turn = v.parse().unwrap_or(self.turn),
                ("STATE", "COMPLETE") => self.complete = true,
                _ => {}
            }
        }
    }

    // ---- queries -------------------------------------------------------------

    pub fn player(&self, player_id: u32) -> Option<&Player> {
        self.players.iter().find(|p| p.player_id == player_id)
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

    /// Card ID of the player's current hero.
    pub fn hero_card(&self, player_id: u32) -> Option<&str> {
        let p = self.player(player_id)?;
        let hero_id: u32 = self.entities.get(&p.entity_id)?.tag("HERO_ENTITY")?.parse().ok()?;
        self.entities.get(&hero_id)?.card_id.as_deref()
    }

    /// WON / LOST / TIED for the local player, once the game is decided.
    pub fn result(&self) -> Option<&str> {
        let p = self.player(self.local_player?)?;
        let state = self.entities.get(&p.entity_id)?.tag("PLAYSTATE")?;
        matches!(state, "WON" | "LOST" | "TIED").then_some(state)
    }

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
}
