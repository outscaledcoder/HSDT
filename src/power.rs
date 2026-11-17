//! Turns Power.log lines into events.
//!
//! Only `GameState.*` lines are used. Hearthstone also prints every power a second
//! time as `PowerTaskList.*` (in sync with the animations), which we skip so nothing
//! is applied twice.
//!
//! ```text
//! D 21:36:14.92 GameState.DebugPrintPower() - FULL_ENTITY - Creating ID=4 CardID=
//! D 21:36:14.92 GameState.DebugPrintPower() -     tag=ZONE value=DECK
//! D 21:37:34.40 GameState.DebugPrintPower() - SHOW_ENTITY - Updating Entity=[... id=50 zone=DECK ...] CardID=TSC_911
//! D 21:40:27.97 GameState.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=STATE value=COMPLETE
//! ```

use regex::Regex;
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntityRef {
    Id(u32),
    /// The literal `GameEntity`.
    Game,
    /// A player, referred to by BattleTag (or `UNKNOWN HUMAN PLAYER`).
    Name(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PowerEvent {
    CreateGame,
    GameEntity { id: u32 },
    Player { id: u32, player_id: u32 },
    /// `FULL_ENTITY - Creating`. Tag lines that follow belong to this entity.
    FullEntity { id: u32, card_id: String },
    /// `FULL_ENTITY - Updating`.
    UpdateEntity { entity: EntityRef, card_id: String },
    /// A hidden card is revealed (drawn by us, played by the opponent, ...).
    ShowEntity { entity: EntityRef, card_id: String },
    /// A card transforms into another card.
    ChangeEntity { entity: EntityRef, card_id: String },
    HideEntity { entity: EntityRef, tag: String, value: String },
    TagChange { entity: EntityRef, tag: String, value: String },
    /// An indented `tag=X value=Y` line under one of the entity events above.
    Tag { tag: String, value: String },
    BlockStart,
    BlockEnd,
    PlayerName { player_id: u32, name: String },
    GameType(String),
    FormatType(String),
    /// Mulligan choice header: `id=1 Player=Name#1234 TaskList=... ChoiceType=MULLIGAN`.
    MulliganFor { name: String },
    /// First entity of a choice: tells us which PlayerID the preceding `MulliganFor` name has.
    ChoiceEntity { player_id: u32 },
    Other,
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid regex")
}

static TAG: LazyLock<Regex> = LazyLock::new(|| re(r"^tag=(\S+) value=(\S+)"));
static TAG_CHANGE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^TAG_CHANGE Entity=(.+) tag=(\S+) value=(\S+)"));
static FULL_CREATE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^FULL_ENTITY - Creating ID=(\d+) CardID=(\S*)"));
static FULL_UPDATE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^FULL_ENTITY - Updating (.+) CardID=(\S*)$"));
static SHOW: LazyLock<Regex> =
    LazyLock::new(|| re(r"^SHOW_ENTITY - Updating Entity=(.+) CardID=(\S*)$"));
static CHANGE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^CHANGE_ENTITY - Updating Entity=(.+) CardID=(\S*)$"));
static HIDE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^HIDE_ENTITY - Entity=(.+) tag=(\S+) value=(\S+)"));
static GAME_ENTITY: LazyLock<Regex> = LazyLock::new(|| re(r"^GameEntity EntityID=(\d+)"));
static PLAYER: LazyLock<Regex> = LazyLock::new(|| re(r"^Player EntityID=(\d+) PlayerID=(\d+)"));
static PLAYER_NAME: LazyLock<Regex> = LazyLock::new(|| re(r"^PlayerID=(\d+), PlayerName=(.+)$"));
static BRACKET_ID: LazyLock<Regex> = LazyLock::new(|| re(r" id=(\d+)"));
static BRACKET_PLAYER: LazyLock<Regex> = LazyLock::new(|| re(r" player=(\d+)\]"));
static MULLIGAN: LazyLock<Regex> =
    LazyLock::new(|| re(r"^id=\d+ Player=(.+) TaskList=\S* ChoiceType=MULLIGAN"));

/// Parses one log line. Returns `None` for lines the tracker doesn't care about.
pub fn parse_line(line: &str) -> Option<PowerEvent> {
    // "D 21:36:14.9211557 GameState.DebugPrintPower() - <body>"
    let rest = line.trim_end().get(2..)?;
    let (_time, rest) = rest.split_once(' ')?;
    let (method, body) = rest.split_once(" - ")?;
    let body = body.trim();
    match method {
        "GameState.DebugPrintPower()" => Some(parse_power(body)),
        "GameState.DebugPrintGame()" => parse_game_info(body),
        "GameState.DebugPrintEntityChoices()" => parse_choices(body),
        _ => None,
    }
}

fn parse_power(b: &str) -> PowerEvent {
    use PowerEvent as E;
    let s = |c: &regex::Captures, i: usize| c[i].to_string();
    let n = |c: &regex::Captures, i: usize| c[i].parse::<u32>().unwrap_or(0);

    if b.starts_with("tag=") {
        if let Some(c) = TAG.captures(b) {
            return E::Tag { tag: s(&c, 1), value: s(&c, 2) };
        }
    } else if b.starts_with("TAG_CHANGE") {
        if let Some(c) = TAG_CHANGE.captures(b) {
            return E::TagChange { entity: parse_entity(&c[1]), tag: s(&c, 2), value: s(&c, 3) };
        }
    } else if b.starts_with("BLOCK_START") {
        return E::BlockStart;
    } else if b.starts_with("BLOCK_END") {
        return E::BlockEnd;
    } else if b.starts_with("FULL_ENTITY") {
        if let Some(c) = FULL_CREATE.captures(b) {
            return E::FullEntity { id: n(&c, 1), card_id: s(&c, 2) };
        }
        if let Some(c) = FULL_UPDATE.captures(b) {
            return E::UpdateEntity { entity: parse_entity(&c[1]), card_id: s(&c, 2) };
        }
    } else if b.starts_with("SHOW_ENTITY") {
        if let Some(c) = SHOW.captures(b) {
            return E::ShowEntity { entity: parse_entity(&c[1]), card_id: s(&c, 2) };
        }
    } else if b.starts_with("CHANGE_ENTITY") {
        if let Some(c) = CHANGE.captures(b) {
            return E::ChangeEntity { entity: parse_entity(&c[1]), card_id: s(&c, 2) };
        }
    } else if b.starts_with("HIDE_ENTITY") {
        if let Some(c) = HIDE.captures(b) {
            return E::HideEntity { entity: parse_entity(&c[1]), tag: s(&c, 2), value: s(&c, 3) };
        }
    } else if b == "CREATE_GAME" {
        return E::CreateGame;
    } else if let Some(c) = GAME_ENTITY.captures(b) {
        return E::GameEntity { id: n(&c, 1) };
    } else if let Some(c) = PLAYER.captures(b) {
        return E::Player { id: n(&c, 1), player_id: n(&c, 2) };
    }
    E::Other
}

fn parse_game_info(b: &str) -> Option<PowerEvent> {
    if let Some(c) = PLAYER_NAME.captures(b) {
        return Some(PowerEvent::PlayerName {
            player_id: c[1].parse().ok()?,
            name: c[2].trim().to_string(),
        });
    }
    if let Some(t) = b.strip_prefix("GameType=") {
        return Some(PowerEvent::GameType(t.to_string()));
    }
    if let Some(t) = b.strip_prefix("FormatType=") {
        return Some(PowerEvent::FormatType(t.to_string()));
    }
    None
}

fn parse_choices(b: &str) -> Option<PowerEvent> {
    if let Some(c) = MULLIGAN.captures(b) {
        return Some(PowerEvent::MulliganFor { name: c[1].to_string() });
    }
    if b.starts_with("Entities[0]=") {
        let c = BRACKET_PLAYER.captures(b)?;
        return Some(PowerEvent::ChoiceEntity { player_id: c[1].parse().ok()? });
    }
    None
}

/// Entities show up as a number, `GameEntity`, a player name, or a bracketed
/// description like `[entityName=Fireball id=42 zone=HAND zonePos=3 cardId=CS2_029 player=1]`.
pub fn parse_entity(s: &str) -> EntityRef {
    let s = s.trim();
    if let Ok(id) = s.parse() {
        return EntityRef::Id(id);
    }
    if s.starts_with('[') {
        if let Some(id) = BRACKET_ID.captures(s).and_then(|c| c[1].parse().ok()) {
            return EntityRef::Id(id);
        }
    }
    if s == "GameEntity" {
        return EntityRef::Game;
    }
    EntityRef::Name(s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_lines() {
        let ev = parse_line(
            "D 21:37:34.4012647 GameState.DebugPrintPower() - SHOW_ENTITY - Updating Entity=[entityName=UNKNOWN ENTITY [cardType=INVALID] id=50 zone=DECK zonePos=0 cardId= player=2] CardID=TSC_911",
        );
        assert_eq!(
            ev,
            Some(PowerEvent::ShowEntity { entity: EntityRef::Id(50), card_id: "TSC_911".into() })
        );

        let ev = parse_line(
            "D 21:40:27.9701545 GameState.DebugPrintPower() - TAG_CHANGE Entity=UNKNOWN HUMAN PLAYER tag=PLAYSTATE value=LOST ",
        );
        assert_eq!(
            ev,
            Some(PowerEvent::TagChange {
                entity: EntityRef::Name("UNKNOWN HUMAN PLAYER".into()),
                tag: "PLAYSTATE".into(),
                value: "LOST".into()
            })
        );

        let ev = parse_line("D 21:36:14.9211557 GameState.DebugPrintPower() -         tag=ZONE value=DECK");
        assert_eq!(ev, Some(PowerEvent::Tag { tag: "ZONE".into(), value: "DECK".into() }));

        let ev = parse_line(
            "D 21:36:14.9211557 GameState.DebugPrintPower() -     FULL_ENTITY - Creating ID=78 CardID=GAME_005",
        );
        assert_eq!(ev, Some(PowerEvent::FullEntity { id: 78, card_id: "GAME_005".into() }));

        let ev = parse_line("D 21:36:14.9211557 GameState.DebugPrintGame() - PlayerID=2, PlayerName=Someone#1234");
        assert_eq!(ev, Some(PowerEvent::PlayerName { player_id: 2, name: "Someone#1234".into() }));
    }

    #[test]
    fn skips_power_task_list_duplicates() {
        assert_eq!(
            parse_line("D 21:40:27.9701545 PowerTaskList.DebugPrintPower() -     TAG_CHANGE Entity=GameEntity tag=STATE value=COMPLETE "),
            None
        );
    }

    #[test]
    fn parses_mulligan_owner() {
        assert_eq!(
            parse_line("D 21:40:54.44 GameState.DebugPrintEntityChoices() - id=1 Player=Foo#2133 TaskList=6 ChoiceType=MULLIGAN CountMin=0 CountMax=3"),
            Some(PowerEvent::MulliganFor { name: "Foo#2133".into() })
        );
        assert_eq!(
            parse_line("D 21:40:54.44 GameState.DebugPrintEntityChoices() -   Entities[0]=[entityName=UNKNOWN ENTITY [cardType=INVALID] id=10 zone=DECK zonePos=0 cardId= player=1]"),
            Some(PowerEvent::ChoiceEntity { player_id: 1 })
        );
    }
}
