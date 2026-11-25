//! Importing decks and game history from Hearthstone Deck Tracker's data files
//! (`%APPDATA%\HearthstoneDeckTracker\PlayerDecks.xml` and `DeckStats.xml`).

use crate::cards::default_hero_dbf;
use crate::deckstring::{self, DeckCode};
use crate::store::{GameRecord, GameResult};
use crate::watcher::Shared;
use quick_xml::Reader;
use quick_xml::events::Event;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Default, PartialEq)]
pub struct ImportSummary {
    pub decks: usize,
    pub games: usize,
    /// Games already in the history.
    pub skipped: usize,
}

pub fn hdt_data_dir() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("APPDATA")?).join("HearthstoneDeckTracker");
    dir.join("PlayerDecks.xml").exists().then_some(dir)
}

/// Copies HDT's overlay settings (what its deck lists show, where they sit, how big
/// and how see-through they are) from its config.xml, so the lists look as they do in
/// HDT. Returns false when HDT's settings weren't found.
pub fn copy_overlay_settings(set: &mut crate::settings::Settings) -> bool {
    let Some(path) = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("HearthstoneDeckTracker").join("config.xml")) else {
        return false;
    };
    let Ok(xml) = std::fs::read_to_string(path) else { return false };
    apply_overlay_settings(&xml, set);
    true
}

/// `copy_overlay_settings` on the text of HDT's config.xml.
fn apply_overlay_settings(xml: &str, set: &mut crate::settings::Settings) {
    use crate::settings::{Anchor, CardTheme};
    // config.xml is flat: <Name>value</Name> per setting.
    let value = |tag: &str| {
        let start = xml.find(&format!("<{tag}>"))? + tag.len() + 2;
        let end = start + xml[start..].find(&format!("</{tag}>"))?;
        Some(xml[start..end].trim().to_string())
    };
    let flag = |tag: &str| value(tag).map(|v| v.eq_ignore_ascii_case("true"));
    let percent = |tag: &str| value(tag).and_then(|v| v.parse::<f32>().ok()).map(|v| v / 100.0);

    set.theme = CardTheme::Framed;
    set.mana_crystal = false;
    let flags: [(&str, &mut bool, bool); 8] = [
        ("HideInMenu", &mut set.hide_in_menus, false),
        ("HideInBackground", &mut set.hide_in_background, false),
        ("HighlightCardsInHand", &mut set.highlight_in_hand, false),
        ("HighlightDiscarded", &mut set.highlight_discarded, false),
        ("HighlightLastDrawn", &mut set.highlight_last_drawn, false),
        ("RemoveCardsFromDeck", &mut set.remove_drawn_cards, false),
        ("ShowDeckTitle", &mut set.deck_title, false),
        ("ShowDeckWins", &mut set.deck_record, false),
    ];
    for (tag, field, invert) in flags {
        if let Some(v) = flag(tag) {
            *field = v != invert;
        }
    }
    if let Some(v) = flag("OverlayCardAnimations") {
        set.card_animations = v;
    }
    if let Some(v) = flag("HideDrawChances") {
        set.draw_chance_box = !v;
    }
    if let Some(v) = flag("HideOpponentDrawChances") {
        set.opponent_draw_chance_box = !v;
    }
    if let (Some(age), Some(marks)) = (flag("HideOpponentCardAge"), flag("HideOpponentCardMarks")) {
        set.opponent_hand = !(age && marks);
    }
    // Yours: its right edge at PlayerDeckLeft% of the width. Theirs: its left edge.
    let p = &mut set.player_deck;
    p.anchor = Anchor::Right;
    if let Some(v) = percent("PlayerDeckLeft") { p.x = (1.0 - v).max(0.0) }
    if let Some(v) = percent("PlayerDeckTop") { p.y = v }
    if let Some(v) = percent("OverlayPlayerScaling") { p.scale = v }
    if let Some(v) = percent("PlayerOpacity") { p.opacity = v }
    if let Some(v) = flag("HidePlayerCards") { p.show = !v }
    let o = &mut set.opponent_deck;
    o.anchor = Anchor::Left;
    if let Some(v) = percent("OpponentDeckLeft") { o.x = v }
    if let Some(v) = percent("OpponentDeckTop") { o.y = v }
    if let Some(v) = percent("OverlayOpponentScaling") { o.scale = v }
    if let Some(v) = percent("OpponentOpacity") { o.opacity = v }
    if let Some(v) = flag("HideOpponentCards") { o.show = !v }
    if let Some(v) = percent("PlayerDeckHeight") { set.player_deck_height = v }
    if let Some(v) = percent("OpponentDeckHeight") { set.opponent_deck_height = v }

    // The rest of the overlay: where each widget sits (HDT keeps them across the 4:3
    // middle of the window; the opponent's counters and effects from the bottom up),
    // and which ones it hides.
    let widgets: [(&mut crate::settings::Placement, Anchor, &str, &str, &str); 8] = [
        (&mut set.player_counters, Anchor::Board, "PlayerCountersHorizontal", "PlayerCountersVertical", "HidePlayerCounters"),
        (&mut set.opponent_counters, Anchor::BoardBottom, "OpponentCountersHorizontal", "OpponentCountersVertical", "HideOpponentCounters"),
        (&mut set.player_effects, Anchor::Board, "PlayerActiveEffectsHorizontal", "PlayerActiveEffectsVertical", "HidePlayerActiveEffects"),
        (&mut set.opponent_effects, Anchor::BoardBottom, "OpponentActiveEffectsHorizontal", "OpponentActiveEffectsVertical", "HideOpponentActiveEffects"),
        (&mut set.player_resources, Anchor::Board, "PlayerMaxResourcesHorizontal", "PlayerMaxResourcesVertical", "HidePlayerMaxResourcesWidget"),
        (&mut set.opponent_resources, Anchor::Board, "OpponentMaxResourcesHorizontal", "OpponentMaxResourcesVertical", "HideOpponentMaxResourcesWidget"),
        (&mut set.player_attack, Anchor::Board, "AttackIconPlayerHorizontalPosition", "AttackIconPlayerVerticalPosition", "HidePlayerAttackIcon"),
        (&mut set.opponent_attack, Anchor::Board, "AttackIconOpponentHorizontalPosition", "AttackIconOpponentVerticalPosition", "HideOpponentAttackIcon"),
    ];
    for (place, anchor, across, down, hide) in widgets {
        place.anchor = anchor;
        if let Some(v) = percent(across) { place.x = v }
        if let Some(v) = percent(down) { place.y = v }
        if let Some(v) = flag(hide) { place.show = !v }
    }
    let s = &mut set.secrets;
    s.anchor = Anchor::Left;
    if let Some(v) = percent("SecretsLeft") { s.x = v }
    if let Some(v) = percent("SecretsTop") { s.y = v }
    if let Some(v) = value("SecretsPanelScaling").and_then(|v| v.parse().ok()) { s.scale = v }
    if let Some(v) = percent("SecretsOpacity") { s.opacity = v }
    if let Some(v) = flag("RemoveSecretsFromList") { set.remove_eliminated_secrets = v }
    let t = &mut set.timers;
    t.anchor = Anchor::Left;
    if let Some(v) = percent("TimersHorizontalPosition") { t.x = v }
    if let Some(v) = percent("TimersVerticalPosition") { t.y = v }
    if let Some(v) = flag("HideTimers") { t.show = !v }
    if let Some(v) = flag("ShowBoardEntryOrder") { set.board_entry_order = v }
    // HDT keeps its Battlegrounds bar at the top right.
    set.battlegrounds = crate::settings::Placement { anchor: Anchor::Right, x: 0.005, y: 0.01, ..set.battlegrounds };
}

/// Bumped when `copy_overlay_settings` learns more of HDT's settings, so they're
/// copied once more.
pub const OVERLAY_SETTINGS_VERSION: u32 = 3;

pub fn import(shared: &mut Shared) -> Result<ImportSummary, String> {
    if shared.db.is_empty() {
        return Err("Card data hasn't loaded yet. Try again in a moment.".into());
    }
    let dir = hdt_data_dir().ok_or("Hearthstone Deck Tracker's data wasn't found in %APPDATA%.")?;
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).map_err(|e| format!("couldn't read {name}: {e}"));
    let mut summary = ImportSummary::default();

    // Decks. HDT's deck GUIDs link its games to decks.
    let decks = parse(&read("PlayerDecks.xml")?)?;
    let mut by_guid: HashMap<String, (u64, String)> = HashMap::new();
    for node in decks.all("Deck").into_iter().filter(|d| d.child("Cards").is_some()) {
        if node.text_of("IsArenaDeck") == "true" || node.text_of("IsDungeonDeck") == "true" {
            continue;
        }
        let class = class_id(node.text_of("Class"));
        let mut code = DeckCode { format: 1, heroes: default_hero_dbf(&class).into_iter().collect(), ..DeckCode::default() };
        for card in node.child("Cards").map(|c| c.all("Card")).unwrap_or_default() {
            let count: u32 = card.text_of("Count").parse().unwrap_or(1);
            if let Some(c) = shared.db.get(card.text_of("Id")) {
                code.cards.push((c.dbf_id, count));
            }
        }
        if code.cards.is_empty() {
            continue;
        }
        let name = node.text_of("Name").to_string();
        let hs_id = node.text_of("HsId").parse().ok().filter(|&id: &u64| id != 0);
        let id = shared.import_deck(name.clone(), deckstring::encode(&code), &code, hs_id, "hdt");
        if node.text_of("Archived") == "true" {
            if let Some(d) = shared.store.deck_mut(id) {
                d.archived = true;
            }
        }
        by_guid.insert(node.text_of("DeckId").to_string(), (id, name));
        summary.decks += 1;
    }
    shared.store.save_decks()?;

    // Games, grouped by deck in DeckStats.xml.
    if let Ok(stats) = read("DeckStats.xml") {
        let stats = parse(&stats)?;
        let mut games = Vec::new();
        collect_games(&stats, None, &mut games);
        // Games the tracker recorded itself, which HDT may have recorded too. Only
        // these are compared by minute and class: two quick HDT games against the
        // same class in one minute are both kept (their HDT ids tell them apart).
        let ours: Vec<(String, String)> = shared
            .store
            .games
            .iter()
            .filter(|g| g.source != "hdt")
            .map(|g| (g.start.get(..16).unwrap_or_default().to_string(), g.opponent_class.clone()))
            .collect();
        for (deck_guid, game) in games {
            let mut record = game_record(game);
            if let Some((id, name)) = deck_guid.and_then(|g| by_guid.get(g)) {
                record.deck_id = Some(*id);
                record.deck_name = name.clone();
            }
            // The tracker may have recorded the same game itself.
            let minute = record.start.get(..16).unwrap_or_default();
            let seen = ours.iter().any(|(m, class)| m == minute && *class == record.opponent_class);
            if seen || shared.store.add_game(record).is_none() {
                summary.skipped += 1;
            } else {
                summary.games += 1;
            }
        }
        shared.store.save_games()?;
    }
    Ok(summary)
}

/// Every `<Game>` with the GUID of the deck it was played with.
fn collect_games<'a>(node: &'a Node, deck: Option<&'a str>, out: &mut Vec<(Option<&'a str>, &'a Node)>) {
    let deck = node.child("DeckId").map(|d| d.text.as_str()).or(deck);
    for child in &node.children {
        if child.name == "Game" {
            out.push((deck, child));
        } else {
            collect_games(child, deck, out);
        }
    }
}

fn game_record(g: &Node) -> GameRecord {
    let start = g.text_of("StartTime");
    let end = g.text_of("EndTime");
    let duration = match (seconds_of_day(start), seconds_of_day(end)) {
        (Some(a), Some(b)) => (b - a).rem_euclid(86400.0) as u32,
        _ => 0,
    };
    let game_type = match g.text_of("GameType") {
        "" => match g.text_of("GameMode") {
            "Ranked" => "GT_RANKED",
            "Casual" => "GT_CASUAL",
            "Arena" => "GT_ARENA",
            "Brawl" => "GT_TAVERNBRAWL",
            "Friendly" => "GT_VS_FRIEND",
            "Practice" => "GT_VS_AI",
            "Battlegrounds" => "GT_BATTLEGROUNDS",
            _ => "",
        }
        .to_string(),
        t => t.to_string(),
    };
    let format = match g.text_of("Format") {
        "Wild" => "FT_WILD",
        "Standard" => "FT_STANDARD",
        "Classic" => "FT_CLASSIC",
        "Twist" => "FT_TWIST",
        _ => "",
    };
    GameRecord {
        key: format!("hdt:{}", g.text_of("GameId")),
        start: start.get(..19).unwrap_or(start).replace('T', " "),
        duration_secs: duration,
        game_type,
        format: format.into(),
        result: match g.text_of("Result") {
            "Win" => GameResult::Win,
            "Loss" => GameResult::Loss,
            "Draw" | "Tie" => GameResult::Tie,
            _ => GameResult::Unknown,
        },
        conceded: g.text_of("WasConceded") == "true",
        player_name: g.text_of("PlayerName").into(),
        opponent_name: g.text_of("OpponentName").into(),
        player_class: class_id(g.text_of("PlayerHero")),
        opponent_class: class_id(g.text_of("OpponentHero")),
        player_hero: g.text_of("PlayerHeroCardId").into(),
        opponent_hero: g.text_of("OpponentHeroCardId").into(),
        went_first: match g.text_of("Coin") {
            "true" => Some(false),
            "false" => Some(true),
            _ => None,
        },
        turns: g.text_of("Turns").parse().unwrap_or(0),
        note: g.text_of("Note").into(),
        source: "hdt".into(),
        ..GameRecord::default()
    }
}

/// "Demon Hunter" -> "DEMONHUNTER"
fn class_id(name: &str) -> String {
    name.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase()
}

/// "2026-11-17T21:36:14.1687819+01:00" -> seconds since midnight.
fn seconds_of_day(t: &str) -> Option<f64> {
    let time = t.split('T').nth(1)?;
    let mut parts = time.get(..8)?.split(':').map(|p| p.parse::<f64>().ok());
    Some(parts.next()?? * 3600.0 + parts.next()?? * 60.0 + parts.next()??)
}

/// Just enough of an XML tree for HDT's files.
#[derive(Debug, Default)]
struct Node {
    name: String,
    text: String,
    children: Vec<Node>,
}

impl Node {
    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }
    fn text_of(&self, name: &str) -> &str {
        self.child(name).map_or("", |c| c.text.trim())
    }
    /// All descendants called `name` (not looking inside matches).
    fn all(&self, name: &str) -> Vec<&Node> {
        let mut out = Vec::new();
        for c in &self.children {
            if c.name == name {
                out.push(c);
            } else {
                out.extend(c.all(name));
            }
        }
        out
    }
}

fn parse(xml: &str) -> Result<Node, String> {
    let mut reader = Reader::from_str(xml);
    let mut stack = vec![Node { name: "#document".into(), ..Node::default() }];
    let name_of = |raw: &str| raw.to_string();
    loop {
        match reader.read_event().map_err(|e| format!("bad XML: {e}"))? {
            Event::Start(e) => stack.push(Node { name: name_of(e.local_name().as_ref()), ..Node::default() }),
            Event::Empty(e) => {
                let node = Node { name: name_of(e.local_name().as_ref()), ..Node::default() };
                stack.last_mut().ok_or("bad XML")?.children.push(node);
            }
            Event::End(_) => {
                let node = stack.pop().ok_or("bad XML")?;
                stack.last_mut().ok_or("bad XML: unbalanced tags")?.children.push(node);
            }
            Event::Text(t) => {
                let text: &str = t.as_ref();
                stack.last_mut().ok_or("bad XML")?.text.push_str(text);
            }
            Event::GeneralRef(r) => {
                let entity = r.into_inner();
                let c = match entity.as_ref() {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    e => e
                        .strip_prefix("#x")
                        .and_then(|h| u32::from_str_radix(h, 16).ok())
                        .or_else(|| e.strip_prefix('#').and_then(|d| d.parse().ok()))
                        .and_then(char::from_u32),
                };
                if let Some(c) = c {
                    stack.last_mut().ok_or("bad XML")?.text.push(c);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let root = stack.pop().ok_or("bad XML")?;
    if !stack.is_empty() {
        return Err("bad XML: unclosed tags".into());
    }
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_hdt_overlay_settings() {
        use crate::settings::{Anchor, CardTheme, Settings};
        let xml = "<Config>\n  <CardBarTheme>dark</CardBarTheme><HideInMenu>true</HideInMenu>\n  <HighlightCardsInHand>false</HighlightCardsInHand>\n  <ShowDeckWins>false</ShowDeckWins>\n  <PlayerDeckLeft>99.5</PlayerDeckLeft>\n  <PlayerDeckTop>2</PlayerDeckTop>\n  <PlayerDeckHeight>88</PlayerDeckHeight>\n  <OpponentDeckLeft>0.5</OpponentDeckLeft>\n  <OpponentDeckTop>12.5</OpponentDeckTop>\n  <OverlayOpponentScaling>90</OverlayOpponentScaling>\n  <OpponentOpacity>80</OpponentOpacity>\n</Config>";
        let mut set = Settings { mana_crystal: true, highlight_in_hand: true, deck_record: true, ..Settings::default() };
        apply_overlay_settings(xml, &mut set);
        assert_eq!(set.theme, CardTheme::Framed);
        assert!(!set.mana_crystal && !set.highlight_in_hand && !set.deck_record);
        assert!(set.hide_in_menus, "hidden outside games, as in HDT");
        // Yours: right edge at 99.5% of the width; theirs: left edge at 0.5%.
        assert_eq!(set.player_deck.anchor, Anchor::Right);
        assert!((set.player_deck.x - 0.005).abs() < 1e-6 && (set.player_deck.y - 0.02).abs() < 1e-6);
        assert!((set.player_deck_height - 0.88).abs() < 1e-6);
        assert_eq!(set.opponent_deck.anchor, Anchor::Left);
        assert!((set.opponent_deck.y - 0.125).abs() < 1e-6);
        assert!((set.opponent_deck.scale - 0.9).abs() < 1e-6 && (set.opponent_deck.opacity - 0.8).abs() < 1e-6);
    }

    #[test]
    fn reads_hdt_style_xml() {
        let xml = r#"<?xml version="1.0"?>
<DeckStatsList><DeckStats><DeckStats>
  <DeckId>abc</DeckId>
  <Games><Game>
    <GameId>g1</GameId><PlayerHero>Demon Hunter</PlayerHero><OpponentHero>Paladin</OpponentHero>
    <Coin>true</Coin><GameMode>Ranked</GameMode><Result>Win</Result><Turns>7</Turns>
    <StartTime>2026-11-17T21:36:14.1687819+01:00</StartTime><EndTime>2026-11-17T21:40:28.2+01:00</EndTime>
    <OpponentName>Tom &amp; Jerry</OpponentName><Note>close one</Note>
  </Game></Games>
</DeckStats></DeckStats></DeckStatsList>"#;
        let root = parse(xml).unwrap();
        let mut games = Vec::new();
        collect_games(&root, None, &mut games);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].0, Some("abc"));
        let g = game_record(games[0].1);
        assert_eq!(g.start, "2026-11-17 21:36:14");
        assert_eq!(g.duration_secs, 254);
        assert_eq!(g.game_type, "GT_RANKED");
        assert_eq!(g.result, GameResult::Win);
        assert_eq!(g.player_class, "DEMONHUNTER");
        assert_eq!(g.went_first, Some(false));
        assert_eq!(g.opponent_name, "Tom & Jerry");
        assert_eq!(g.note, "close one");
    }
}
