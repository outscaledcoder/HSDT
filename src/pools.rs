//! What a card's text is about, worked out from the text (English card data): the
//! kind of card its effect applies to ("a Deathrattle minion that costs (3) or less",
//! "a Fire spell", "your Dragons"). Two of HDT's features come from it: synergy
//! highlighting (the cards in your deck a hovered card works with; HDT writes a rule
//! for each card) and the Outfinder's pools (the cards a Discover or random effect can
//! give; HDT adds HSReplay.net's card traits, which aren't available here).

use crate::cards::{Card, CardDb};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

/// A kind of card, as a text describes it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CardFilter {
    /// MINION, SPELL, WEAPON, LOCATION; empty for any.
    pub types: Vec<&'static str>,
    pub races: Vec<&'static str>,
    pub schools: Vec<&'static str>,
    pub mechanics: Vec<&'static str>,
    pub rarity: Option<&'static str>,
    pub cost: Option<i32>,
    pub max_cost: Option<i32>,
    pub min_cost: Option<i32>,
    /// A class named ("a random Mage spell").
    pub class: Option<String>,
    /// "from another class".
    pub other_class: bool,
    /// A Discover: from your class (and neutral cards), unless said otherwise.
    pub discover: bool,
}

impl CardFilter {
    /// Nothing beyond "a card".
    fn is_empty(&self) -> bool {
        self.types.is_empty() && self.races.is_empty() && self.schools.is_empty() && self.mechanics.is_empty() && self.rarity.is_none() && self.cost.is_none() && self.max_cost.is_none() && self.min_cost.is_none()
    }

    /// Whether a card is of this kind (its class aside).
    pub fn matches(&self, c: &Card) -> bool {
        let kind = c.card_type.as_deref().unwrap_or("");
        (self.types.is_empty() || self.types.contains(&kind))
            && (self.races.is_empty() || c.races.iter().any(|r| r == "ALL" || self.races.contains(&r.as_str())))
            && (self.schools.is_empty() || c.spell_school.as_deref().is_some_and(|s| self.schools.contains(&s)))
            && self.mechanics.iter().all(|m| c.mechanics.iter().any(|x| x == m))
            && self.rarity.is_none_or(|r| c.rarity.as_deref() == Some(r))
            && self.cost.is_none_or(|n| c.cost == n)
            && self.max_cost.is_none_or(|n| c.cost <= n)
            && self.min_cost.is_none_or(|n| c.cost >= n)
    }
}

const RACES: [(&str, &str); 13] = [
    ("beast", "BEAST"),
    ("demon", "DEMON"),
    ("dragon", "DRAGON"),
    ("elemental", "ELEMENTAL"),
    ("mech", "MECHANICAL"),
    ("murloc", "MURLOC"),
    ("naga", "NAGA"),
    ("pirate", "PIRATE"),
    ("quilboar", "QUILBOAR"),
    ("totem", "TOTEM"),
    ("undead", "UNDEAD"),
    ("draenei", "DRAENEI"),
    ("dragon", "DRAGON"),
];
const SCHOOLS: [(&str, &str); 7] = [("arcane", "ARCANE"), ("fel", "FEL"), ("fire", "FIRE"), ("frost", "FROST"), ("holy", "HOLY"), ("nature", "NATURE"), ("shadow", "SHADOW")];
const KEYWORDS: [(&str, &str); 17] = [
    ("deathrattle", "DEATHRATTLE"),
    ("battlecry", "BATTLECRY"),
    ("taunt", "TAUNT"),
    ("divine shield", "DIVINE_SHIELD"),
    ("rush", "RUSH"),
    ("charge", "CHARGE"),
    ("lifesteal", "LIFESTEAL"),
    ("windfury", "WINDFURY"),
    ("poisonous", "POISONOUS"),
    ("stealth", "STEALTH"),
    ("reborn", "REBORN"),
    ("combo", "COMBO"),
    ("overload", "OVERLOAD"),
    ("spell damage", "SPELLPOWER"),
    ("choose one", "CHOOSE_ONE"),
    ("outcast", "OUTCAST"),
    ("secret", "SECRET"),
];
const CLASSES: [&str; 11] = ["death knight", "demon hunter", "druid", "hunter", "mage", "paladin", "priest", "rogue", "shaman", "warlock", "warrior"];

/// "a Deathrattle minion", "your Dragons", "a random 1-Cost spell": the verb, then the
/// words before the kind of card.
static PHRASE: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(
        r"\b(draw|draws|discover|random|holding|cast|play|played|summon|recruit|shuffle|your|copy|get|add)\b(?:\s+(?:an?|\d+|two|three|the|other|another|friendly))*((?:\s+(?:\(\d+\)|\d+-cost|[a-z]+))*?)\s+(minions?|spells?|weapons?|secrets?|locations?|beasts?|demons?|dragons?|elementals?|mechs?|murlocs?|naga|pirates?|quilboars?|totems?|undead|draenei)\b",
    )
    .unwrap()
});
static MAX_COST: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"costs? \((\d+)\) or less").unwrap());
static MIN_COST: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"costs? \((\d+)\) or more").unwrap());

/// The kind of card a text's phrase names (`words` before `noun`).
fn filter_of(verb: &str, words: &str, noun: &str, rest: &str) -> CardFilter {
    let mut f = CardFilter { discover: verb == "discover", ..CardFilter::default() };
    let noun = noun.trim_end_matches('s');
    match noun {
        "minion" => f.types.push("MINION"),
        "spell" => f.types.push("SPELL"),
        "weapon" => f.types.push("WEAPON"),
        "location" => f.types.push("LOCATION"),
        "secret" => {
            f.types.push("SPELL");
            f.mechanics.push("SECRET");
        }
        _ => {
            if let Some((_, race)) = RACES.iter().find(|(w, _)| noun.starts_with(w)) {
                f.types.push("MINION");
                f.races.push(race);
            }
        }
    }
    let words = format!(" {} ", words.trim());
    for (w, school) in SCHOOLS {
        if words.contains(&format!(" {w} ")) {
            f.schools.push(school);
        }
    }
    for (w, race) in RACES {
        if words.contains(&format!(" {w} ")) && !f.races.contains(&race) {
            f.races.push(race);
        }
    }
    for (w, m) in KEYWORDS {
        if words.contains(&format!(" {w} ")) && !f.mechanics.contains(&m) {
            f.mechanics.push(m);
        }
    }
    for r in ["legendary", "epic", "rare", "common"] {
        if words.contains(&format!(" {r} ")) {
            f.rarity = Some(match r {
                "legendary" => "LEGENDARY",
                "epic" => "EPIC",
                "rare" => "RARE",
                _ => "COMMON",
            });
        }
    }
    if let Some(n) = words.split_whitespace().find_map(|w| w.strip_suffix("-cost").and_then(|n| n.parse().ok())) {
        f.cost = Some(n);
    }
    for c in CLASSES {
        if words.contains(&format!(" {c} ")) {
            f.class = Some(c.replace(' ', "").to_uppercase());
        }
    }
    // What follows the phrase: "that costs (3) or less", "from another class".
    let next: String = rest.chars().take(40).collect();
    if let Some(n) = MAX_COST.captures(&next).and_then(|c| c[1].parse().ok()) {
        f.max_cost = Some(n);
    }
    if let Some(n) = MIN_COST.captures(&next).and_then(|c| c[1].parse().ok()) {
        f.min_cost = Some(n);
    }
    f.other_class = next.contains("from another class");
    f
}

/// Every kind of card a text names, with the verb before it.
fn phrases(text: &str) -> Vec<(String, CardFilter)> {
    let text = crate::secrets::plain_text(text);
    PHRASE
        .captures_iter(&text)
        .map(|c| {
            let rest = &text[c.get(0).map_or(text.len(), |m| m.end())..];
            let words = format!(" {} ", &c[2]);
            // "Add a random Mage spell": random, whatever the verb.
            let verb = if words.contains(" random ") { "random" } else { &c[1] };
            // Cards already somewhere ("a random enemy minion", "a random Beast in your
            // hand"), or a few named ones ("a random basic Totem"), aren't a pool.
            let somewhere = ["enemy", "friendly", "opponent", "copy", "this", "basic", "other"].iter().any(|w| words.contains(&format!(" {w} ")))
                || ["in your hand", "in your deck", "on the board", "in play"].iter().any(|w| rest.trim_start().starts_with(w));
            let verb = if somewhere && verb == "random" { "target" } else { verb };
            (verb.to_string(), filter_of(verb, &c[2], &c[3], rest))
        })
        .filter(|(_, f)| !f.is_empty())
        .collect()
}

/// More particular than "a minion" or "a spell" (weapons and locations are few enough).
fn particular(f: &CardFilter) -> bool {
    f.types.len() != 1
        || matches!(f.types[0], "WEAPON" | "LOCATION")
        || !f.races.is_empty()
        || !f.schools.is_empty()
        || !f.mechanics.is_empty()
        || f.rarity.is_some()
        || f.cost.is_some()
        || f.max_cost.is_some()
        || f.min_cost.is_some()
}

fn of_type(t: &'static str) -> CardFilter {
    CardFilter { types: vec![t], ..CardFilter::default() }
}

fn with_mechanic(m: &'static str) -> CardFilter {
    CardFilter { mechanics: vec![m], ..CardFilter::default() }
}

/// Whether `word` is in `text` other than as the card's own keyword ("Deathrattle:",
/// "Battlecry and Deathrattle:").
fn mentions(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let rest = &text[at + word.len()..];
        let own_and = rest.starts_with(" and ") && rest.split(':').next().is_some_and(|k| k.split_whitespace().count() <= 3);
        !rest.starts_with(':') && !own_and
    })
}

/// Kinds of card a text cares about without naming them in a phrase: "Deathrattles
/// trigger twice", "Overloaded", "loses Divine Shield", "after you cast a spell".
fn cues(card: &Card, text: &str) -> Vec<CardFilter> {
    let mut out = Vec::new();
    if mentions(text, "deathrattle") {
        out.push(with_mechanic("DEATHRATTLE"));
    }
    if mentions(text, "battlecry") || text.contains("battlecries") {
        out.push(with_mechanic("BATTLECRY"));
    }
    if text.contains("overloaded") || mentions(text, "overload") {
        out.push(with_mechanic("OVERLOAD"));
    }
    if text.contains("lose divine shield") || text.contains("loses divine shield") {
        out.push(with_mechanic("DIVINE_SHIELD"));
    }
    if mentions(text, "secret") {
        out.push(CardFilter { types: vec!["SPELL"], mechanics: vec!["SECRET"], ..CardFilter::default() });
    }
    let spells = ["you cast a spell", "spells you cast", "you've cast", "spellburst"];
    if card.mechanics.iter().any(|m| m == "SPELLBURST") || spells.iter().any(|w| text.contains(w)) {
        out.push(of_type("SPELL"));
    }
    if text.contains("your hero attacks") || text.contains("your weapon") {
        out.push(of_type("WEAPON"));
    }
    out
}

/// HDT's synergy highlighting: every kind of card a card's text says it works with,
/// more particular than "a minion" or "a spell" ("your Dragons", "a Deathrattle minion
/// that costs (3) or less", "a Fire spell", "Overloaded").
pub fn synergies(card: &Card) -> Vec<CardFilter> {
    // Asked for each card on the list every frame while one is hovered: read once.
    static READ: LazyLock<Mutex<HashMap<String, Vec<CardFilter>>>> = LazyLock::new(Default::default);
    let Some(raw) = card.text.as_deref() else { return Vec::new() };
    let key = format!("{}|{raw}", card.mechanics.join(","));
    if let Some(known) = READ.lock().ok().and_then(|m| m.get(&key).cloned()) {
        return known;
    }
    let text = crate::secrets::plain_text(raw);
    let mut out: Vec<CardFilter> = Vec::new();
    for f in phrases(raw).into_iter().map(|(_, f)| f).filter(particular) {
        if !out.contains(&f) {
            out.push(f);
        }
    }
    // A cue a phrase has already said more exactly ("a Deathrattle minion that costs (3)
    // or less") would only widen it.
    let said = |out: &[CardFilter], cue: &CardFilter| out.iter().any(|f| cue.mechanics.iter().all(|m| f.mechanics.contains(m)) && cue.types.iter().all(|t| f.types.contains(t)));
    for cue in cues(card, &text) {
        if !said(&out, &cue) {
            out.push(cue);
        }
    }
    if let Ok(mut m) = READ.lock() {
        m.insert(key, out.clone());
    }
    out
}

/// Whether two cards work together: either one's text names the other's kind.
/// `hovered` holds the hovered card's synergies.
pub fn works_with(hovered_card: &Card, hovered: &[CardFilter], other: &Card) -> bool {
    hovered.iter().any(|f| f.matches(other)) || synergies(other).iter().any(|f| f.matches(hovered_card))
}

/// The Outfinder: the kind of card a Discover or random effect gives.
pub fn random_effect(card: &Card) -> Option<CardFilter> {
    let text = card.text.as_deref()?;
    // Cards "from the past" or "from your deck" aren't a pool of every card.
    let plain = crate::secrets::plain_text(text);
    if plain.contains("from your deck") || plain.contains("from the past") || plain.contains("from your hand") {
        return None;
    }
    phrases(text).into_iter().find(|(verb, _)| verb == "discover" || verb == "random").map(|(_, f)| f)
}

/// The cards a Discover or random effect can give, for a player of `class` (Standard
/// sets only in a Standard game).
pub fn pool<'a>(db: &'a CardDb, f: &CardFilter, class: &str, standard: bool) -> Vec<&'a Card> {
    let neutral = |c: &Card| c.card_class.as_deref() == Some("NEUTRAL") && c.classes.is_empty();
    let mut cards: Vec<&Card> = db
        .deck_cards()
        .filter(|c| f.matches(c))
        .filter(|c| !standard || db.is_standard(c))
        .filter(|c| match (&f.class, f.other_class, f.discover) {
            (Some(named), _, _) => c.has_class(named),
            (None, true, _) => !neutral(c) && !c.has_class(class),
            // A Discover offers your class's cards and neutral ones.
            (None, false, true) => class.is_empty() || c.has_class(class) || neutral(c),
            (None, false, false) => true,
        })
        .collect();
    cards.sort_by(|a, b| (a.cost, &a.name).cmp(&(b.cost, &b.name)));
    cards.dedup_by(|a, b| a.name == b.name);
    cards
}

/// A pool in brief: its size, its card types, its costs (0 to 7+) and its most common
/// keywords, each with its share.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PoolSummary {
    pub size: usize,
    pub types: Vec<(String, usize)>,
    pub costs: [usize; 8],
    pub keywords: Vec<(String, usize)>,
}

pub fn summary(pool: &[&Card]) -> PoolSummary {
    let mut s = PoolSummary { size: pool.len(), ..PoolSummary::default() };
    let mut types: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    let mut keywords: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for c in pool {
        *types.entry(c.card_type.clone().unwrap_or_default()).or_default() += 1;
        s.costs[c.cost.clamp(0, 7) as usize] += 1;
        for m in &c.mechanics {
            if let Some((name, _)) = KEYWORDS.iter().find(|(_, k)| k == m) {
                *keywords.entry(name.to_string()).or_default() += 1;
            }
        }
    }
    s.types = types.into_iter().collect();
    s.types.sort_by(|a, b| b.1.cmp(&a.1));
    s.keywords = keywords.into_iter().collect();
    s.keywords.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    s.keywords.truncate(6);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(text: &str) -> Card {
        serde_json::from_value(serde_json::json!({ "id": "X", "name": "X", "text": text })).unwrap()
    }

    fn minion(cost: i32, mechanics: &[&str], races: &[&str]) -> Card {
        serde_json::from_value(serde_json::json!({ "id": "M", "name": "M", "type": "MINION", "cost": cost, "mechanics": mechanics, "races": races })).unwrap()
    }

    #[test]
    fn reads_what_a_card_is_about() {
        let first = |text: &str| synergies(&card(text)).into_iter().next();
        let raptor = first("<b>Battlecry:</b> Draw a <b>Deathrattle</b> minion that costs (3) or less.").unwrap();
        assert_eq!(raptor.types, ["MINION"]);
        assert_eq!(raptor.mechanics, ["DEATHRATTLE"]);
        assert_eq!(raptor.max_cost, Some(3));
        assert!(raptor.matches(&minion(2, &["DEATHRATTLE"], &[])));
        assert!(!raptor.matches(&minion(4, &["DEATHRATTLE"], &[])));
        assert!(!raptor.matches(&minion(2, &["TAUNT"], &[])));

        let dragons = first("Your Dragons cost (1) less.").unwrap();
        assert_eq!(dragons.races, ["DRAGON"]);
        assert!(dragons.matches(&minion(5, &[], &["DRAGON"])));
        assert!(dragons.matches(&minion(5, &[], &["ALL"])), "an Amalgam is every tribe");

        let fire = first("After you cast a Fire spell, deal 1 damage.").unwrap();
        assert_eq!((fire.types.clone(), fire.schools.clone()), (vec!["SPELL"], vec!["FIRE"]));
        // "a minion" alone says nothing particular.
        assert!(first("Deal 3 damage to a minion.").is_none());
    }

    #[test]
    fn synergies_are_every_kind_named_and_go_both_ways() {
        let both = synergies(&card("Your Dragons cost (1) less. <b>Battlecry:</b> Draw a <b>Deathrattle</b> minion."));
        assert_eq!(both.len(), 2, "{both:?}");
        let dragon = minion(4, &[], &["DRAGON"]);
        let deathrattle = minion(2, &["DEATHRATTLE"], &[]);
        let plain = minion(2, &[], &[]);
        let lord = card("Your Dragons have +1 Attack.");
        // Hovering the Dragon outlines the card that cares about Dragons, and the other
        // way round; a plain minion has nothing to do with it.
        assert!(works_with(&dragon, &synergies(&dragon), &lord));
        assert!(works_with(&lord, &synergies(&lord), &dragon));
        assert!(!works_with(&plain, &synergies(&plain), &lord));
        assert!(works_with(&card("Draw a Deathrattle minion."), &synergies(&card("Draw a Deathrattle minion.")), &deathrattle));
    }

    #[test]
    fn cues_without_a_phrase() {
        let kinds = |text: &str| synergies(&card(text));
        let deathrattle = minion(3, &["DEATHRATTLE"], &[]);
        assert!(kinds("Your <b>Deathrattles</b> trigger twice.").iter().any(|f| f.matches(&deathrattle)));
        // A card's own keyword isn't a cue.
        assert!(kinds("<b>Deathrattle:</b> Deal 2 damage to all minions.").is_empty());
        assert!(kinds("<b>Battlecry and Deathrattle:</b> Get a Coin.").is_empty());
        let overload = minion(3, &["OVERLOAD"], &[]);
        assert!(kinds("Costs (1) less for each Mana Crystal you have <b>Overloaded</b>.").iter().any(|f| f.matches(&overload)));
        let spell: Card = serde_json::from_value(serde_json::json!({ "id": "S", "name": "S", "type": "SPELL" })).unwrap();
        assert!(kinds("Whenever you cast a spell, gain +1 Attack.").iter().any(|f| f.matches(&spell)));
        let weapon: Card = serde_json::from_value(serde_json::json!({ "id": "W", "name": "W", "type": "WEAPON" })).unwrap();
        assert!(kinds("After your hero attacks, draw a card.").iter().any(|f| f.matches(&weapon)));
        let shield = minion(2, &["DIVINE_SHIELD"], &[]);
        assert!(kinds("Whenever a friendly minion loses <b>Divine Shield</b>, gain +2 Attack.").iter().any(|f| f.matches(&shield)));
    }

    #[test]
    fn reads_random_and_discover_pools() {
        let d = random_effect(&card("<b>Discover</b> a 1-Cost minion.")).unwrap();
        assert!(d.discover && d.cost == Some(1) && d.types == ["MINION"]);
        let r = random_effect(&card("Add a random Mage spell to your hand.")).unwrap();
        assert_eq!((r.class.as_deref(), r.types.clone(), r.discover), (Some("MAGE"), vec!["SPELL"], false));
        let other = random_effect(&card("<b>Discover</b> a spell from another class.")).unwrap();
        assert!(other.other_class);
        assert!(random_effect(&card("<b>Discover</b> a card from your deck.")).is_none());
        let s = summary(&[&minion(1, &["TAUNT"], &[]), &minion(1, &[], &[]), &minion(9, &["TAUNT"], &[])]);
        assert_eq!((s.size, s.costs[1], s.costs[7]), (3, 2, 1));
        assert_eq!(s.keywords, [("taunt".to_string(), 2)]);
    }
}
