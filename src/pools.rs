//! What a card's text is about, worked out from the text (English card data): the
//! kind of card its effect applies to ("a Deathrattle minion that costs (3) or less",
//! "a Fire spell", "your Dragons"). Two of HDT's features come from it: synergy
//! highlighting (the cards in your deck a hovered card works with; HDT writes a rule
//! for each card) and the Outfinder's pools (the cards a Discover or random effect can
//! give; HDT adds HSReplay.net's card traits, which aren't available here).

use crate::cards::{Card, CardDb};
use std::sync::LazyLock;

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

/// HDT's synergy highlighting: the kind of card the hovered card works with, if its
/// text names one more particular than "a minion" or "a spell"; or a spell "your
/// spells" go with, a tribe.
pub fn synergy(card: &Card) -> Option<CardFilter> {
    let text = card.text.as_deref()?;
    phrases(text)
        .into_iter()
        .map(|(_, f)| f)
        .find(|f| f.types.len() != 1 || !f.races.is_empty() || !f.schools.is_empty() || !f.mechanics.is_empty() || f.rarity.is_some() || f.cost.is_some() || f.max_cost.is_some() || f.min_cost.is_some())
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
        let raptor = synergy(&card("<b>Battlecry:</b> Draw a <b>Deathrattle</b> minion that costs (3) or less.")).unwrap();
        assert_eq!(raptor.types, ["MINION"]);
        assert_eq!(raptor.mechanics, ["DEATHRATTLE"]);
        assert_eq!(raptor.max_cost, Some(3));
        assert!(raptor.matches(&minion(2, &["DEATHRATTLE"], &[])));
        assert!(!raptor.matches(&minion(4, &["DEATHRATTLE"], &[])));
        assert!(!raptor.matches(&minion(2, &["TAUNT"], &[])));

        let dragons = synergy(&card("Your Dragons cost (1) less.")).unwrap();
        assert_eq!(dragons.races, ["DRAGON"]);
        assert!(dragons.matches(&minion(5, &[], &["DRAGON"])));
        assert!(dragons.matches(&minion(5, &[], &["ALL"])), "an Amalgam is every tribe");

        let fire = synergy(&card("After you cast a Fire spell, deal 1 damage.")).unwrap();
        assert_eq!((fire.types.clone(), fire.schools.clone()), (vec!["SPELL"], vec!["FIRE"]));
        // "a minion" alone says nothing particular.
        assert!(synergy(&card("Deal 3 damage to a minion.")).is_none());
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
