//! Card database, downloaded from HearthstoneJSON and cached on disk.

use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};

/// Re-download after this long so new expansions and patches get picked up.
const MAX_CACHE_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// A card's rarity, shown by the colour of its gem. `Free` covers cards with no
/// rarity (basic, generated and token cards).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Rarity {
    #[default]
    Free,
    Common,
    Rare,
    Epic,
    Legendary,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Card {
    pub id: String,
    #[serde(rename = "dbfId", default)]
    pub dbf_id: u32,
    /// MINION, SPELL, WEAPON, HERO, HERO_POWER, LOCATION, ENCHANTMENT…
    #[serde(rename = "type", default)]
    pub card_type: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub cost: i32,
    #[serde(default)]
    pub rarity: Option<String>,
    #[serde(rename = "cardClass", default)]
    pub card_class: Option<String>,
    /// Multi-class cards list every class here.
    #[serde(default)]
    pub classes: Vec<String>,
    #[serde(default)]
    pub set: Option<String>,
    #[serde(default)]
    pub collectible: bool,
    #[serde(default)]
    pub text: Option<String>,
    /// The card's flavor text (HDT shows it under the card's picture).
    #[serde(default)]
    pub flavor: Option<String>,
    #[serde(default)]
    pub mechanics: Vec<String>,
    /// The keywords its text names without having them ("Give a minion Taunt").
    #[serde(rename = "referencedTags", default)]
    pub referenced_tags: Vec<String>,
    #[serde(rename = "spellSchool", default)]
    pub spell_school: Option<String>,
    #[serde(default)]
    pub races: Vec<String>,
    /// Battlegrounds tavern tier.
    #[serde(rename = "techLevel", default)]
    pub tech_level: Option<u32>,
    #[serde(rename = "isBattlegroundsPoolMinion", default)]
    pub bg_pool_minion: bool,
    /// Battlegrounds: only in Duos games.
    #[serde(rename = "isBattlegroundsDuosExclusive", default)]
    pub bg_duos_only: bool,
    /// Reprints (e.g. Core versions) name the card they count as a copy of.
    #[serde(rename = "countAsCopyOfDbfId", default)]
    pub copy_of_dbf: Option<u32>,
    /// Death Knight runes: blood, frost, unholy.
    #[serde(rename = "runeCost", default)]
    pub rune_cost: Option<RuneCost>,
    /// Legendary minions (the dragon around their portrait).
    #[serde(default)]
    pub elite: bool,
    #[serde(default)]
    pub attack: Option<i64>,
    #[serde(default)]
    pub health: Option<i64>,
    /// Battlegrounds: a golden minion names its normal version.
    #[serde(rename = "battlegroundsNormalDbfId", default)]
    pub bg_normal_dbf: Option<u32>,
}

/// A Death Knight card's rune cost (only blood runes are counted, for G'huun).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct RuneCost {
    #[serde(default)]
    pub blood: i64,
}

impl Card {
    pub fn rarity(&self) -> Rarity {
        match self.rarity.as_deref() {
            Some("COMMON") => Rarity::Common,
            Some("RARE") => Rarity::Rare,
            Some("EPIC") => Rarity::Epic,
            Some("LEGENDARY") => Rarity::Legendary,
            _ => Rarity::Free,
        }
    }
    pub fn is_secret(&self) -> bool {
        self.mechanics.iter().any(|m| m == "SECRET")
    }
    pub fn has_class(&self, class: &str) -> bool {
        self.card_class.as_deref() == Some(class) || self.classes.iter().any(|c| c == class)
    }
}

#[derive(Default)]
pub struct CardDb {
    by_id: HashMap<String, Card>,
    by_dbf: HashMap<u32, String>,
    /// Sets currently in Standard (best guess, see `guess_standard_sets`).
    standard_sets: HashSet<String>,
    /// Every collectible secret, cheapest first: the secrets helper asks for them
    /// every frame, and scanning all cards each time is wasteful.
    secret_ids: Vec<String>,
    /// Uncollectible cards by the card whose ID they extend: the tokens a card makes
    /// ("EX1_573t" for "EX1_573") and its Choose One options ("EX1_573a").
    tokens_by_base: HashMap<String, Vec<String>>,
    /// Each set's uncollectible cards, by their name in lower case, to spot the ones a
    /// card's text names.
    tokens_by_set: HashMap<String, Vec<(String, String)>>,
    /// Collectible cards of two words or more, by their name as printed (a Standard
    /// printing if there is one), longest first: the ones a card's text names.
    named_cards: Vec<(String, String)>,
}

/// The card an uncollectible card's ID extends: "EX1_573" for "EX1_573t", "EX1_573t2"
/// or the Choose One option "EX1_573a".
fn token_base(id: &str) -> Option<String> {
    let (prefix, seg) = id.rsplit_once('_')?;
    let digits = seg.len() - seg.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (number, rest) = seg.split_at(digits);
    let token = rest.strip_prefix('t').is_some_and(|r| r.len() <= 4 && r.chars().all(|c| c.is_ascii_digit() || c.is_ascii_lowercase()));
    let option = rest.len() == 1 && ('a'..='d').contains(&rest.chars().next()?);
    (!number.is_empty() && (token || option)).then(|| format!("{prefix}_{number}"))
}

/// Whether `name` is in `text` as a word (both lower case).
fn names(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + name.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

impl CardDb {
    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        let cards: Vec<Card> =
            serde_json::from_slice(bytes).map_err(|e| format!("bad card data: {e}"))?;
        let mut db = CardDb::default();
        for card in cards {
            if card.dbf_id != 0 {
                db.by_dbf.insert(card.dbf_id, card.id.clone());
            }
            db.by_id.insert(card.id.clone(), card);
        }
        db.standard_sets = guess_standard_sets(db.by_id.values());
        let mut secrets: Vec<&Card> = db.by_id.values().filter(|c| c.collectible && c.is_secret()).collect();
        secrets.sort_by(|a, b| a.cost.cmp(&b.cost).then_with(|| a.name.cmp(&b.name)));
        db.secret_ids = secrets.into_iter().map(|c| c.id.clone()).collect();
        // Some sets have uncollectible cards named after a keyword ("Battlecry",
        // "Deathrattle"): every card's text would name them.
        let keywords: HashSet<String> = db
            .by_id
            .values()
            .flat_map(|c| c.mechanics.iter().chain(&c.referenced_tags))
            .map(|m| m.to_lowercase().replace('_', " "))
            .collect();
        for c in db.by_id.values() {
            if c.collectible || c.card_type.as_deref().is_none_or(|t| t == "ENCHANTMENT") {
                continue;
            }
            if let Some(base) = token_base(&c.id) {
                db.tokens_by_base.entry(base).or_default().push(c.id.clone());
            }
            let named = c.name.chars().count() >= 4 && !keywords.contains(&c.name.to_lowercase());
            if let Some(set) = c.set.as_ref().filter(|_| named) {
                db.tokens_by_set.entry(set.clone()).or_default().push((c.name.to_lowercase(), c.id.clone()));
            }
        }
        for v in db.tokens_by_base.values_mut() {
            v.sort();
        }
        // Longest names first, so "Wisp Spirit" is found before the "Spirit" inside it.
        for v in db.tokens_by_set.values_mut() {
            v.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.cmp(b)));
        }
        let mut named: HashMap<&str, &Card> = HashMap::new();
        for c in db.by_id.values().filter(|c| c.collectible && c.name.contains(' ') && !keywords.contains(&c.name.to_lowercase())) {
            let better = |old: &Card| (!db.is_standard(c), c.id.len(), &c.id) < (!db.is_standard(old), old.id.len(), &old.id);
            if named.get(c.name.as_str()).is_none_or(|old| better(old)) {
                named.insert(&c.name, c);
            }
        }
        let mut named: Vec<(String, String)> = named.into_iter().map(|(name, c)| (name.to_string(), c.id.clone())).collect();
        named.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.cmp(b)));
        db.named_cards = named;
        Ok(db)
    }

    /// Loads the cached card data for `locale`, downloading it if it is missing,
    /// stale, or `refresh` is set. Falls back to a stale cache when the download fails.
    pub fn load(locale: &str, refresh: bool) -> Result<Self, String> {
        let path = data_dir().join(format!("cards.{locale}.json"));
        let age = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok());
        let fresh = matches!(age, Some(a) if a < MAX_CACHE_AGE);

        if fresh && !refresh {
            if let Ok(db) = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| Self::from_json(&b)) {
                return Ok(db);
            }
        }
        let url = format!("https://api.hearthstonejson.com/v1/latest/{locale}/cards.json");
        match http_get(&url).map_err(|e| format!("couldn't download card data: {e}")) {
            Ok(bytes) => {
                let db = Self::from_json(&bytes)?;
                let _ = crate::store::write_atomic(&path, &bytes);
                Ok(db)
            }
            Err(download_err) => std::fs::read(&path)
                .map_err(|_| download_err.clone())
                .and_then(|b| Self::from_json(&b))
                .map_err(|_| download_err),
        }
    }

    pub fn get(&self, card_id: &str) -> Option<&Card> {
        self.by_id.get(card_id)
    }

    pub fn by_dbf(&self, dbf_id: u32) -> Option<&Card> {
        self.by_id.get(self.by_dbf.get(&dbf_id)?)
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    /// A minion by its name in lower case (a Battlegrounds one if there are several).
    pub fn minion_named(&self, name: &str) -> Option<&Card> {
        self.by_id
            .values()
            .filter(|c| c.name.len() == name.len() && c.card_type.as_deref() == Some("MINION") && c.name.to_lowercase() == name)
            .min_by_key(|c| (!c.id.starts_with("BG"), c.id.len(), c.id.as_str()))
    }

    pub fn name<'a>(&'a self, card_id: &'a str) -> &'a str {
        self.get(card_id).map_or(card_id, |c| c.name.as_str())
    }

    /// A golden Battlegrounds minion's normal version (other cards as they are).
    pub fn bg_normal_id<'a>(&'a self, card_id: &'a str) -> &'a str {
        self.get(card_id)
            .and_then(|c| c.bg_normal_dbf)
            .and_then(|dbf| self.by_dbf(dbf))
            .map_or(card_id, |c| c.id.as_str())
    }

    /// The cards a card makes or names, worked out from the card data (HDT writes a rule
    /// for each card; those aren't available): the tokens and Choose One options whose
    /// ID extends its own (or its original's, for a reprint), the uncollectible cards of
    /// its set its text names, then the collectible ones it names in full ("Lightning
    /// Bolt"). One of each name, at most eight.
    pub fn related(&self, card_id: &str) -> Vec<&Card> {
        let Some(card) = self.get(card_id) else { return Vec::new() };
        let original = self.original(card_id);
        let mut ids: Vec<&str> = Vec::new();
        for base in [card_id, original] {
            ids.extend(self.tokens_by_base.get(base).into_iter().flatten().map(String::as_str));
        }
        let mut text = card.text.as_deref().map(crate::secrets::plain_text).unwrap_or_default();
        if !text.is_empty() {
            let own = card.name.to_lowercase();
            let sets = [card.set.as_deref(), self.get(original).and_then(|c| c.set.as_deref())];
            for set in sets.into_iter().flatten() {
                for (name, id) in self.tokens_by_set.get(set).into_iter().flatten() {
                    if *name != own && names(&text, name) {
                        ids.push(id);
                        // A name found is used up: the shorter names inside it aren't others.
                        text = text.replace(name.as_str(), &" ".repeat(name.len()));
                    }
                }
            }
            // As printed, capitals and all: "Lightning Bolt", not the words in a sentence.
            let mut printed: String = card.text.as_deref().unwrap_or("").replace('\n', " ").split('<').map(|p| p.split_once('>').map_or(p, |(_, after)| after)).collect();
            for (name, id) in &self.named_cards {
                if *name != card.name && names(&printed, name) {
                    ids.push(id);
                    printed = printed.replace(name.as_str(), &" ".repeat(name.len()));
                }
            }
        }
        let mut seen = HashSet::new();
        ids.into_iter()
            .filter_map(|id| self.get(id))
            .filter(|c| c.id != card.id && c.name != card.name && seen.insert(c.name.clone()))
            .take(8)
            .collect()
    }

    /// The card a reprint was first printed as: the one it counts as, or else the card
    /// of the same name whose ID its own ends with ("EX1_573" for "CORE_EX1_573"), which
    /// is where its tokens are.
    fn original<'a>(&'a self, card_id: &'a str) -> &'a str {
        let counted = self.canonical_id(card_id);
        if counted != card_id {
            return counted;
        }
        let Some(card) = self.get(card_id) else { return card_id };
        let mut rest = card_id;
        while let Some((_, tail)) = rest.split_once('_') {
            // The last part alone is a number, never a card.
            if !tail.contains('_') {
                break;
            }
            if self.get(tail).is_some_and(|c| c.name == card.name) {
                return tail;
            }
            rest = tail;
        }
        card_id
    }

    /// The card a reprint counts as, so a Core copy matches the original in a deck list.
    pub fn canonical_id<'a>(&'a self, card_id: &'a str) -> &'a str {
        self.get(card_id)
            .and_then(|c| c.copy_of_dbf)
            .and_then(|dbf| self.by_dbf(dbf))
            .map_or(card_id, |c| c.id.as_str())
    }

    /// Collectible secrets a player of `class` could have in this format.
    /// The Excavate treasures of one rarity ("COMMON", "RARE", "EPIC", "LEGENDARY").
    /// Legendary treasures are per class. The treasures are the uncollectible
    /// `WW_001t…` and `DEEP_999t…` cards (their enchantments end in a letter).
    pub fn excavate_treasures(&self, rarity: &str, class: &str) -> Vec<&Card> {
        let numbered = |id: &str, prefix: &str, digits_needed: bool| {
            id.strip_prefix(prefix).is_some_and(|rest| (!digits_needed || !rest.is_empty()) && rest.bytes().all(|b| b.is_ascii_digit()))
        };
        let mut out: Vec<&Card> = self
            .by_id
            .values()
            .filter(|c| numbered(&c.id, "WW_001t", false) || numbered(&c.id, "DEEP_999t", true))
            .filter(|c| c.rarity.as_deref() == Some(rarity))
            .filter(|c| rarity != "LEGENDARY" || c.card_class.as_deref() == Some(class))
            .collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    /// A deck's class ("WARRIOR"), from its hero; empty if the hero isn't known.
    pub fn deck_class(&self, deck: &crate::deckstring::DeckCode) -> String {
        deck.heroes.first().and_then(|&h| self.by_dbf(h)?.card_class.clone()).unwrap_or_default()
    }

    /// The cards a deck can hold: collectible, not a hero portrait.
    pub fn deck_cards(&self) -> impl Iterator<Item = &Card> {
        self.by_id.values().filter(|c| c.collectible && c.set.as_deref() != Some("HERO_SKINS") && c.card_type.as_deref() != Some("HERO_POWER"))
    }

    /// Whether a card is in a Standard set (best guess, see `guess_standard_sets`).
    pub fn is_standard(&self, card: &Card) -> bool {
        card.set.as_deref().is_some_and(|s| self.standard_sets.contains(s))
    }

    pub fn secrets(&self, class: &str, format: Option<&str>) -> Vec<&Card> {
        let standard = format == Some("FT_STANDARD");
        let mut out: Vec<&Card> = self
            .secret_ids
            .iter()
            .filter_map(|id| self.by_id.get(id))
            .filter(|c| c.has_class(class))
            .filter(|c| !standard || c.set.as_deref().is_some_and(|s| self.standard_sets.contains(s)))
            .collect();
        out.dedup_by(|a, b| a.name == b.name);
        out
    }

    /// Every minion in the Battlegrounds tavern pool, any tier.
    pub fn battlegrounds_minions_any(&self) -> impl Iterator<Item = &Card> {
        self.by_id.values().filter(|c| c.bg_pool_minion)
    }

    /// Battlegrounds minions currently in the tavern pool, for one tier (the Duos-only
    /// ones in Duos games only). With the lobby's tribes known, only minions of those
    /// tribes (any of a minion's), of every tribe, or of none.
    pub fn battlegrounds_minions(&self, tier: u32, duos: bool, tribes: Option<&[String]>) -> Vec<&Card> {
        let in_lobby = |c: &Card| {
            c.races.is_empty() || c.races.iter().any(|r| r == "ALL") || tribes.is_none_or(|t| c.races.iter().any(|r| t.contains(r)))
        };
        let mut out: Vec<&Card> = self
            .by_id
            .values()
            .filter(|c| c.bg_pool_minion && c.tech_level == Some(tier) && (duos || !c.bg_duos_only) && in_lobby(c))
            .collect();
        out.sort_by(|a, b| a.races.cmp(&b.races).then_with(|| a.name.cmp(&b.name)));
        out
    }
}

/// HearthstoneJSON doesn't say which sets are in Standard. Standard is Core plus
/// roughly the last two years of expansions, and newer sets have higher dbfIds, so
/// take the six most recent full-size expansions. Early in a year this can include a
/// set that just rotated out, which for a secrets list is harmless.
fn guess_standard_sets<'a>(cards: impl Iterator<Item = &'a Card>) -> HashSet<String> {
    const NOT_EXPANSIONS: &[&str] = &["HERO_SKINS", "CORE", "CORE_HIDDEN", "LEGACY", "VANILLA", "EXPERT1", "BASIC", "EVENT"];
    let mut newest: HashMap<&str, (u32, u32)> = HashMap::new();
    for c in cards.filter(|c| c.collectible) {
        if let Some(set) = c.set.as_deref() {
            let entry = newest.entry(set).or_default();
            entry.0 = entry.0.max(c.dbf_id);
            entry.1 += 1;
        }
    }
    let mut expansions: Vec<(&str, u32)> = newest
        .into_iter()
        .filter(|(set, (_, count))| *count >= 100 && !NOT_EXPANSIONS.contains(set))
        .map(|(set, (max, _))| (set, max))
        .collect();
    expansions.sort_by(|a, b| b.1.cmp(&a.1));
    expansions
        .into_iter()
        .take(6)
        .map(|(s, _)| s.to_string())
        .chain(["CORE".to_string(), "EVENT".to_string()])
        .collect()
}

/// The HTTP client every download shares.
fn agent() -> Result<&'static ureq::Agent, String> {
    AGENT.as_ref().map_err(Clone::clone)
}

static AGENT: LazyLock<Result<ureq::Agent, String>> = LazyLock::new(|| {
    let tls = native_tls::TlsConnector::new().map_err(|e| format!("TLS setup failed: {e}"))?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(std::sync::Arc::new(tls))
        .timeout(Duration::from_secs(90))
        .user_agent(concat!("hs-tracker/", env!("CARGO_PKG_VERSION")))
        .build())
});

pub fn http_get(url: &str) -> Result<Vec<u8>, String> {
    let resp = agent()?.get(url).call().map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    resp.into_reader()
        .take(64 << 20)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// `%LOCALAPPDATA%\hs-tracker` on Windows.
pub fn data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("hs-tracker")
}

/// The card's art cropped to a strip, for deck list rows. Same for every language.
pub fn tile_url(card_id: &str) -> String {
    format!("https://art.hearthstonejson.com/v1/tiles/{card_id}.png")
}

/// The full rendered card, for hover previews.
pub fn render_url(card_id: &str, locale: &str) -> String {
    format!("https://art.hearthstonejson.com/v1/render/latest/{locale}/256x/{card_id}.png")
}

/// "DEMONHUNTER" -> "Demon Hunter".
pub fn class_name(class: &str) -> String {
    match class {
        "DEATHKNIGHT" => "Death Knight".into(),
        "DEMONHUNTER" => "Demon Hunter".into(),
        "" => String::new(),
        other => {
            let lower = other.to_lowercase();
            let mut chars = lower.chars();
            chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
        }
    }
}

/// Hero dbfIds Hearthstone uses in deck codes, by class.
pub fn default_hero_dbf(class: &str) -> Option<u32> {
    Some(match class {
        "WARRIOR" => 7,
        "SHAMAN" => 1066,
        "ROGUE" => 930,
        "PALADIN" => 671,
        "HUNTER" => 31,
        "DRUID" => 274,
        "WARLOCK" => 893,
        "MAGE" => 637,
        "PRIEST" => 813,
        "DEMONHUNTER" => 56550,
        "DEATHKNIGHT" => 78065,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A card's related cards: its tokens and Choose One options by ID (a reprint finds
    /// its original's), and the uncollectible cards of its set its text names; never
    /// enchantments, the card itself, or a name twice.
    #[test]
    fn related_cards_from_the_card_data() {
        let db = CardDb::from_json(
            br#"[{"id":"AA_001","dbfId":1,"name":"Grove Caller","set":"AA","type":"MINION","collectible":true,"mechanics":["BATTLECRY"],"text":"<b>Battlecry:</b> Summon a 2/2 Treant. Add a <b>Wisp Spirit</b> to your hand."},
                 {"id":"AA_090t","dbfId":11,"name":"Battlecry","set":"AA","type":"SPELL"},
                 {"id":"CORE_AA_003","dbfId":12,"name":"Choice","set":"CORE","type":"SPELL","collectible":true,"text":"<b>Choose One -</b> Draw a card; or gain 3 Armor."},
                 {"id":"AA_001t","dbfId":2,"name":"Treant","set":"AA","type":"MINION"},
                 {"id":"AA_001e","dbfId":3,"name":"Grove Blessing","set":"AA","type":"ENCHANTMENT"},
                 {"id":"AA_050t","dbfId":4,"name":"Wisp Spirit","set":"AA","type":"SPELL"},
                 {"id":"AA_060t","dbfId":5,"name":"Spirit","set":"AA","type":"MINION"},
                 {"id":"BB_070t","dbfId":6,"name":"Wisp Spirit","set":"BB","type":"SPELL"},
                 {"id":"AA_003","dbfId":7,"name":"Choice","set":"AA","type":"SPELL","collectible":true,"text":"<b>Choose One -</b> Draw a card; or gain 3 Armor."},
                 {"id":"AA_003a","dbfId":8,"name":"Draw","set":"AA","type":"SPELL"},
                 {"id":"AA_003b","dbfId":9,"name":"Armor Up","set":"AA","type":"SPELL"},
                 {"id":"CORE_AA_001","dbfId":10,"name":"Grove Caller","set":"CORE","type":"MINION","collectible":true,"countAsCopyOfDbfId":1,"text":"<b>Battlecry:</b> Summon a 2/2 Treant."},
                 {"id":"CC_001","dbfId":13,"name":"Bolt Caller","set":"CC","type":"MINION","collectible":true,"text":"<b>Battlecry:</b> Cast Lightning Bolt."},
                 {"id":"CC_002","dbfId":14,"name":"Storm Watcher","set":"CC","type":"MINION","collectible":true,"text":"Whenever a lightning bolt strikes, gain +1 Attack."},
                 {"id":"DD_005","dbfId":15,"name":"Lightning Bolt","set":"DD","type":"SPELL","collectible":true}]"#,
        )
        .unwrap();
        let ids = |id| db.related(id).iter().map(|c| c.id.as_str()).collect::<Vec<_>>();
        assert_eq!(
            ids("AA_001"),
            ["AA_001t", "AA_050t"],
            "the token, then the named card of its set (not \"Spirit\" inside it, not the keyword, not the enchantment)"
        );
        assert_eq!(ids("AA_003"), ["AA_003a", "AA_003b"], "Choose One options");
        assert_eq!(ids("CORE_AA_001"), ["AA_001t"], "a reprint finds the token of the card it counts as");
        assert_eq!(ids("CORE_AA_003"), ["AA_003a", "AA_003b"], "and of the card its ID ends with");
        assert!(ids("AA_001t").is_empty());
        assert_eq!(ids("CC_001"), ["DD_005"], "a collectible card of another set, named in full");
        assert!(ids("CC_002").is_empty(), "the same words in a sentence aren't the card");
    }

    /// A tier's minions are the pool minions of that tier; Duos-only ones only in Duos.
    #[test]
    fn battlegrounds_tier_minions() {
        let db = CardDb::from_json(
            br#"[{"id":"BG_A","dbfId":1,"name":"Solo","techLevel":2,"isBattlegroundsPoolMinion":true},
                 {"id":"BGDUO_B","dbfId":2,"name":"Duo","techLevel":2,"isBattlegroundsPoolMinion":true,"isBattlegroundsDuosExclusive":true},
                 {"id":"BG_A_G","dbfId":3,"name":"Solo","techLevel":2},
                 {"id":"BG_C","dbfId":4,"name":"Higher","techLevel":3,"isBattlegroundsPoolMinion":true}]"#,
        )
        .unwrap();
        let names = |duos| db.battlegrounds_minions(2, duos, None).iter().map(|c| c.name.as_str()).collect::<Vec<_>>();
        assert_eq!(names(false), ["Solo"]);
        assert_eq!(names(true), ["Duo", "Solo"]);
    }
}
