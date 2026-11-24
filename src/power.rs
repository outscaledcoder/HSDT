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
    /// `no_account`: GameAccountId=[hi=0 lo=0], an AI or Battlegrounds' stand-in player.
    Player { id: u32, player_id: u32, no_account: bool },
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
    /// `BLOCK_START BlockType=PLAY Entity=[...] ... Target=[...]`: something happening
    /// (a card played, an attack, a trigger) and everything it causes, until BLOCK_END.
    BlockStart { block_type: String, entity: Option<EntityRef>, target: Option<EntityRef> },
    BlockEnd,
    PlayerName { player_id: u32, name: String },
    GameType(String),
    FormatType(String),
    /// Mulligan choice header: `id=1 Player=Name#1234 TaskList=... ChoiceType=MULLIGAN`.
    MulliganFor { name: String },
    /// First entity of a choice: tells us which PlayerID the preceding `MulliganFor` name has.
    ChoiceEntity { player_id: u32 },
    /// `SHUFFLE_DECK PlayerID=1`: whatever we knew about the order of that deck is gone.
    ShuffleDeck { player_id: u32 },
    /// Hearthstone started (true) or stopped (false) spectating someone else's game.
    Spectating(bool),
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
static PLAYER: LazyLock<Regex> = LazyLock::new(|| re(r"^Player EntityID=(\d+) PlayerID=(\d+)(?: GameAccountId=\[hi=(\d+) lo=(\d+)\])?"));
static PLAYER_NAME: LazyLock<Regex> = LazyLock::new(|| re(r"^PlayerID=(\d+), PlayerName=(.+)$"));
static BRACKET_ID: LazyLock<Regex> = LazyLock::new(|| re(r" id=(\d+)"));
static BRACKET_PLAYER: LazyLock<Regex> = LazyLock::new(|| re(r" player=(\d+)\]"));
static MULLIGAN: LazyLock<Regex> =
    LazyLock::new(|| re(r"^id=\d+ Player=(.+) TaskList=\S* ChoiceType=MULLIGAN"));
static BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^BLOCK_START BlockType=(\S+) Entity=(.*?) EffectCardId=.*? Target=(.*?)(?: SubOption=|$)")
});
static BLOCK_TYPE: LazyLock<Regex> = LazyLock::new(|| re(r"^BLOCK_START BlockType=(\S+)"));
static SHUFFLE: LazyLock<Regex> = LazyLock::new(|| re(r"^SHUFFLE_DECK PlayerID=(\d+)"));

/// Time of day a log line was written, in seconds: "D 21:36:14.9211557 ..." -> 77774.92.
pub fn line_time(line: &str) -> Option<f64> {
    let t = line.get(2..)?.split(' ').next()?;
    let mut parts = t.split(':');
    let h: f64 = parts.next()?.parse().ok()?;
    let m: f64 = parts.next()?.parse().ok()?;
    let s: f64 = parts.next()?.parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + s)
}

/// Parses one log line. Returns `None` for lines the tracker doesn't care about.
pub fn parse_line(line: &str) -> Option<PowerEvent> {
    // "D 21:36:14.9211557 GameState.DebugPrintPower() - <body>"
    let rest = line.trim_end().get(2..)?;
    let (_time, rest) = rest.split_once(' ')?;
    // Spectator mode is announced on lines of their own ("Begin Spectating 1st player",
    // "Start Spectator Game", "End Spectator Mode"), not under GameState.
    if rest.starts_with("Begin Spectating") || rest.starts_with("Start Spectator") {
        return Some(PowerEvent::Spectating(true));
    }
    if rest.starts_with("End Spectator") {
        return Some(PowerEvent::Spectating(false));
    }
    let (method, body) = rest.split_once(" - ")?;
    let body = body.trim();
    match method {
        "GameState.DebugPrintPower()" => Some(parse_power(body)),
        "GameState.DebugPrintGame()" => parse_game_info(body),
        "GameState.DebugPrintEntityChoices()" => parse_choices(body),
        _ => None,
    }
}

/// Parses a `PowerTaskList.DebugPrintPower()` line: the game's changes printed again
/// as Hearthstone shows them on screen (the same powers, seconds later). `None` for
/// other lines.
pub fn parse_shown_line(line: &str) -> Option<PowerEvent> {
    let rest = line.trim_end().get(2..)?;
    let (_time, rest) = rest.split_once(' ')?;
    let (method, body) = rest.split_once(" - ")?;
    (method == "PowerTaskList.DebugPrintPower()").then(|| parse_power(body.trim()))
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
        if let Some(c) = BLOCK.captures(b) {
            let entity = Some(parse_entity(&c[2])).filter(|e| *e != EntityRef::Id(0));
            let target = Some(parse_entity(&c[3])).filter(|e| *e != EntityRef::Id(0));
            return E::BlockStart { block_type: s(&c, 1), entity, target };
        }
        let block_type = BLOCK_TYPE.captures(b).map(|c| s(&c, 1)).unwrap_or_default();
        return E::BlockStart { block_type, entity: None, target: None };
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
    } else if b.starts_with("SHUFFLE_DECK") {
        if let Some(c) = SHUFFLE.captures(b) {
            return E::ShuffleDeck { player_id: n(&c, 1) };
        }
    } else if b == "CREATE_GAME" {
        return E::CreateGame;
    } else if let Some(c) = GAME_ENTITY.captures(b) {
        return E::GameEntity { id: n(&c, 1) };
    } else if let Some(c) = PLAYER.captures(b) {
        let no_account = c.get(3).is_some_and(|hi| hi.as_str() == "0") && c.get(4).is_some_and(|lo| lo.as_str() == "0");
        return E::Player { id: n(&c, 1), player_id: n(&c, 2), no_account };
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
    fn parses_blocks_and_times() {
        let line = "D 21:37:34.4012647 GameState.DebugPrintPower() - BLOCK_START BlockType=ATTACK Entity=[entityName=Bloodfen Raptor id=38 zone=PLAY zonePos=1 cardId=CS2_172 player=2] EffectCardId=System.Collections.Generic.List`1[System.String] EffectIndex=0 Target=[entityName=Garrosh Hellscream id=64 zone=PLAY zonePos=0 cardId=HERO_01 player=1] SubOption=-1 ";
        assert_eq!(
            parse_line(line),
            Some(PowerEvent::BlockStart {
                block_type: "ATTACK".into(),
                entity: Some(EntityRef::Id(38)),
                target: Some(EntityRef::Id(64)),
            })
        );
        assert!((line_time(line).unwrap() - (21.0 * 3600.0 + 37.0 * 60.0 + 34.4012647)).abs() < 1e-6);

        let play = "D 1:2:3.0 GameState.DebugPrintPower() - BLOCK_START BlockType=PLAY Entity=[entityName=Armor Up! id=65 zone=PLAY zonePos=0 cardId=HERO_01bp player=1] EffectCardId=System.Collections.Generic.List`1[System.String] EffectIndex=0 Target=0 SubOption=-1 ";
        assert_eq!(
            parse_line(play),
            Some(PowerEvent::BlockStart { block_type: "PLAY".into(), entity: Some(EntityRef::Id(65)), target: None })
        );
    }

    #[test]
    fn skips_power_task_list_duplicates() {
        assert_eq!(
            parse_line("D 21:40:27.9701545 PowerTaskList.DebugPrintPower() -     TAG_CHANGE Entity=GameEntity tag=STATE value=COMPLETE "),
            None
        );
    }

    #[test]
    fn parses_shuffles_and_spectator_mode() {
        assert_eq!(
            parse_line("D 21:36:39.3877677 GameState.DebugPrintPower() -     SHUFFLE_DECK PlayerID=2"),
            Some(PowerEvent::ShuffleDeck { player_id: 2 })
        );
        assert_eq!(parse_line("D 13:33:06.5310591 Begin Spectating 1st player"), Some(PowerEvent::Spectating(true)));
        assert_eq!(parse_line("D 14:09:30.2063660 Start Spectator Game"), Some(PowerEvent::Spectating(true)));
        assert_eq!(parse_line("D 14:09:41.5373680 End Spectator Mode"), Some(PowerEvent::Spectating(false)));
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
