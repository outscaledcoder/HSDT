//! Counters: running totals that some cards care about ("for each spell you've cast
//! this game"), shown for a player only when one of their cards mentions it.

use crate::cards::{Card, CardDb};
use crate::counter_cards as cc;
use crate::game::{Entity, Event, Game};
use crate::secrets::plain_text;
use crate::ui::i18n::tr;
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq)]
pub struct Counter {
    /// Its name in English (which counter it is).
    pub label: &'static str,
    /// Its name as shown: in the window's language, or the name of the card it's named
    /// after in the card language (as HDT does).
    pub title: String,
    pub value: String,
    /// The player's card that made this counter relevant, shown as its icon.
    pub icon: Option<String>,
    /// Cards to show when hovering it (the treasures the next Excavate can give).
    pub related: Vec<String>,
}

enum Source {
    /// A total Hearthstone keeps on the player.
    Tag(&'static str),
    /// Next Jade Golem's size: the game counts golems summoned so far.
    JadeGolem,
    /// Different spell schools among spells this player has played.
    SpellSchools,
    /// The rarity of the next Excavate treasure.
    Excavate,
}

/// Excavate digs up a Common treasure, then Rare, Epic and (for classes that have
/// one) Legendary, then starts over.
const EXCAVATE_TIERS: [(&str, &str); 4] = [("Common", "COMMON"), ("Rare", "RARE"), ("Epic", "EPIC"), ("Legendary", "LEGENDARY")];

struct Def {
    label: &'static str,
    source: Source,
    /// Shown when one of the player's cards has any of these in its text.
    keywords: &'static [&'static str],
    /// Also shown for every hero of this class.
    class: Option<&'static str>,
    /// HDT's cards for it: one of them in the deck makes it show too.
    cards: &'static [&'static str],
}

const DEFS: &[Def] = &[
    Def { label: "Corpses", source: Source::Tag("CORPSES"), keywords: &["corpse"], class: Some("DEATHKNIGHT"), cards: &[] },
    Def {
        label: "Spells cast",
        source: Source::Tag("NUM_SPELLS_PLAYED_THIS_GAME"),
        keywords: &["spells you've cast this game", "spell you've cast this game", "spells cast this game"],
        class: None,
        cards: cc::PLAYED_SPELLS,
    },
    Def {
        label: "Minions died",
        source: Source::Tag("NUM_FRIENDLY_MINIONS_THAT_DIED_THIS_GAME"),
        keywords: &["minions that died this game", "minions died this game"],
        class: None,
        cards: cc::FRIENDLY_MINIONS_DIED_THIS_GAME,
    },
    Def {
        label: "Armor gained",
        source: Source::Tag("ARMOR_GAINED_THIS_GAME"),
        keywords: &["armor this game", "armor you've gained"],
        class: None,
        cards: &[],
    },
    Def {
        label: "Healed",
        source: Source::Tag("AMOUNT_HEALED_THIS_GAME"),
        keywords: &["healed this game", "restored this game", "health this game"],
        class: None,
        cards: cc::AMOUNT_HEALED_THIS_GAME,
    },
    Def {
        label: "Hero Power used",
        source: Source::Tag("NUM_TIMES_HERO_POWER_USED_THIS_GAME"),
        keywords: &["hero power this game", "used your hero power"],
        class: None,
        cards: cc::HERO_POWERS_THIS_GAME,
    },
    Def { label: "Herald", source: Source::Tag("HERALD_COLOSSAL_AMOUNT"), keywords: &["herald"], class: None, cards: cc::HERALD },
    Def {
        label: "Mana spent",
        source: Source::Tag("NUM_RESOURCES_SPENT_THIS_GAME"),
        keywords: &["mana this game", "you've spent this game"],
        class: None,
        cards: &[],
    },
    Def { label: "Spell schools", source: Source::SpellSchools, keywords: &["spell school"], class: None, cards: cc::PLAYED_SPELL_SCHOOLS },
    Def { label: "Jade Golem", source: Source::JadeGolem, keywords: &["jade golem"], class: None, cards: cc::JADE_GOLEM },
    Def { label: "Excavate Tier", source: Source::Excavate, keywords: &["excavate"], class: None, cards: cc::EXCAVATE_TIER },
];

/// Counters worth showing for `player`. `cards` are the card IDs that player is known
/// to have (deck list, cards seen), which decide what's relevant.
pub fn counters(game: &Game, db: &CardDb, player: u32, cards: &[&str]) -> Vec<Counter> {
    // Battlegrounds has counters of its own instead (HDT shows only those there).
    let mut out = if game.is_battlegrounds() {
        if game.local_player == Some(player) { bg_counters(game, db, player) } else { Vec::new() }
    } else {
        constructed_counters(game, db, player, cards)
    };
    for c in &mut out {
        c.title = title_of(c.label, db);
    }
    out
}

/// Counters named after a card, shown with that card's name in the card language.
const NAMED_AFTER: &[(&str, &str)] = &[
    ("Jade Golem", "CFM_712_t01"),
    ("C'Thun", "OG_280"),
    ("Abyssal Curse", "TSC_955t"),
    ("Kil'jaeden", "GDB_145"),
    ("Moon Cycle", "EDR_895t"),
    ("Wheel of DEATH", "TOY_529"),
    ("Pogo-Hopper", "BOT_283"),
    ("Chaotic Tendril", "YOG_514"),
    ("Astral Automaton", "TTN_401"),
    ("Jade Display", "TOY_803"),
    ("Infest the Scullery", "JAIL_200"),
    ("Tyrande", "EDR_464"),
    ("Ceaseless Expanse", "GDB_142"),
    ("Golakka Depths", "TLC_426"),
    ("Anachronos", "RLK_919"),
    ("Ashalon", "TLC_229t14"),
    ("Animal Companion", "CORE_NEW1_031"),
    ("Ancestral Automaton", "BG_TTN_401"),
    ("Beetle", "BG28_603t"),
    ("Blood Gem Barrage", "BG34_689"),
    ("Blood Gem", "BG20_GEM"),
    ("Eternal Knight", "BG25_008"),
];

fn title_of(label: &'static str, db: &CardDb) -> String {
    NAMED_AFTER
        .iter()
        .find(|(l, _)| *l == label)
        .and_then(|(_, id)| db.get(id))
        .map_or_else(|| tr(label).to_string(), |c| c.name.clone())
}

fn constructed_counters(game: &Game, db: &CardDb, player: u32, cards: &[&str]) -> Vec<Counter> {
    let class = game.hero_card(player).and_then(|h| db.get(h)?.card_class.clone()).unwrap_or_default();
    // (card, its text), in a fixed order so the icon doesn't flicker between cards.
    let mut ids: Vec<&str> = cards.iter().copied().collect::<HashSet<_>>().into_iter().collect();
    ids.sort_unstable();
    let texts: Vec<(&str, String)> =
        ids.into_iter().filter_map(|id| Some((id, plain_text(db.get(id)?.text.as_deref()?)))).collect();
    let known: HashSet<&str> = cards.iter().copied().collect();
    let mut out: Vec<Counter> = DEFS
        .iter()
        .filter_map(|d| {
            let about = texts
                .iter()
                .find(|(_, t)| d.keywords.iter().any(|k| t.contains(k)))
                .map(|(id, _)| id.to_string())
                .or_else(|| d.cards.iter().find(|id| known.contains(*id)).map(|id| id.to_string()));
            if about.is_none() && d.class.is_none_or(|c| c != class) {
                return None;
            }
            let (value, related) = value_of(d, game, db, player, &class);
            Some(Counter { label: d.label, title: String::new(), value, icon: about, related })
        })
        .collect();
    out.extend(hdt_counters(game, db, player, cards, &class));
    out
}

fn value_of(def: &Def, game: &Game, db: &CardDb, player: u32, class: &str) -> (String, Vec<String>) {
    let value = match def.source {
        Source::Tag(tag) => game.player_tag(player, tag).to_string(),
        Source::JadeGolem => {
            let next = game.player_tag(player, "JADE_GOLEM") + 1;
            format!("{next}/{next}")
        }
        Source::Excavate => {
            // CURRENT_EXCAVATE_TIER counts the treasures dug up so far, which is also
            // the tier of the next one, wrapping after the class's highest tier.
            let dug = game.player_tag(player, "CURRENT_EXCAVATE_TIER").max(0) as usize;
            let max = (game.player_tag(player, "MAX_EXCAVATE_TIER") as usize).clamp(2, 3);
            let (name, rarity) = EXCAVATE_TIERS[dug % (max + 1)];
            let treasures = db.excavate_treasures(rarity, class).into_iter().map(|c| c.id.clone()).collect();
            return (tr(name).to_string(), treasures);
        }
        Source::SpellSchools => {
            let schools: HashSet<&str> = game
                .events
                .iter()
                .filter_map(|e| match e {
                    Event::Played { player: p, entity, .. } if *p == player => game.entities.get(entity),
                    _ => None,
                })
                .filter_map(|e| db.get(e.card_id.as_deref()?)?.spell_school.as_deref())
                .collect();
            schools.len().to_string()
        }
    };
    (value, Vec::new())
}

// ---- HDT's other counters ---------------------------------------------------------------

/// What a counter sees: the game, the card data, and whose counter it is.
struct Ctx<'a> {
    game: &'a Game,
    db: &'a CardDb,
    player: u32,
}

/// A counter's value: as shown, and as a number (for when it starts to matter), and
/// the cards behind it when they aren't simply its cards in the deck (the minions
/// Anachronos sent away, the Adaptations Ashalon gives).
struct Count {
    shown: String,
    amount: i64,
    cards: Vec<String>,
}

fn count(n: i64) -> Option<Count> {
    Some(Count { cards: Vec::new(), shown: n.to_string(), amount: n })
}

impl<'a> Ctx<'a> {
    fn entity(&self, id: u32) -> Option<&'a Entity> {
        self.game.entities.get(&id)
    }

    fn card_of(&self, id: u32) -> Option<&'a Card> {
        self.db.get(self.entity(id)?.card_id.as_deref()?)
    }

    fn mine(&self, id: u32) -> bool {
        self.entity(id).and_then(|e| e.controller()) == Some(self.player)
    }

    /// The cards this player played (not hero powers): (turn, entity, card).
    fn played(&self) -> impl Iterator<Item = (u32, u32, &'a Card)> + '_ {
        self.game.events.iter().filter_map(move |e| match e {
            Event::Played { turn, player, entity, .. } if *player == self.player => {
                let card = self.card_of(*entity)?;
                (card.card_type.as_deref() != Some("HERO_POWER")).then_some((*turn, *entity, card))
            }
            _ => None,
        })
    }

    /// Cards moving between zones once play has begun: (turn, entity, from, to).
    fn moves(&self) -> impl Iterator<Item = (u32, u32, &'a str, &'a str)> + '_ {
        self.game.events.iter().filter_map(|e| match e {
            Event::Moved { turn, entity, from, to, setup: false } => Some((*turn, *entity, from.as_str(), to.as_str())),
            _ => None,
        })
    }

    /// Minions that came into play on this player's side.
    fn summoned(&self) -> impl Iterator<Item = &'a Card> + '_ {
        self.moves()
            .filter(|(_, id, from, to)| *to == "PLAY" && *from != "PLAY" && self.mine(*id))
            .filter_map(|(_, id, _, _)| self.card_of(id))
            .filter(|c| c.card_type.as_deref() == Some("MINION"))
    }

    /// Minions that died (either side, or this player's): (turn, card).
    fn died(&self, mine_only: bool) -> impl Iterator<Item = (u32, &'a Card)> + '_ {
        self.moves()
            .filter(move |(_, id, from, to)| *from == "PLAY" && *to == "GRAVEYARD" && (!mine_only || self.mine(*id)))
            .filter_map(|(turn, id, _, _)| Some((turn, self.card_of(id)?)))
            .filter(|(_, c)| c.card_type.as_deref() == Some("MINION"))
    }

    /// How many of these cards (enchantments, tokens) came into play on this side.
    fn entered(&self, ids: &[&str]) -> i64 {
        self.moves()
            .filter(|(_, id, from, to)| *to == "PLAY" && *from != "PLAY" && self.mine(*id))
            .filter(|(_, id, _, _)| self.entity(*id).and_then(|e| e.card_id.as_deref()).is_some_and(|c| ids.contains(&c)))
            .count() as i64
    }

    /// A tag on the newest of these cards on `side`'s side (an enchantment or token
    /// carrying a counter's number), if there is one.
    fn on_card(&self, ids: &[&str], tag: &str, side: u32) -> Option<i64> {
        self.game
            .entities
            .iter()
            .filter(|(_, e)| e.controller() == Some(side) && e.card_id.as_deref().is_some_and(|c| ids.contains(&c)))
            .max_by_key(|(id, _)| **id)
            .map(|(_, e)| e.int_tag(tag))
    }

    /// A tag the game keeps on the player, or on one of their entities.
    fn tag_anywhere(&self, tag: &str) -> i64 {
        let on_player = self.game.player_tag(self.player, tag);
        let on_cards = self.game.entities.values().filter(|e| e.controller() == Some(self.player)).map(|e| e.int_tag(tag)).max().unwrap_or(0);
        on_player.max(on_cards)
    }

    /// The enchantments among some cards.
    fn enchantments(&self, ids: &'static [&'static str]) -> Vec<&'static str> {
        ids.iter().copied().filter(|id| self.db.get(id).is_some_and(|c| c.card_type.as_deref() == Some("ENCHANTMENT"))).collect()
    }

    fn other(&self) -> u32 {
        self.game.players.iter().map(|p| p.player_id).find(|&p| p != self.player).unwrap_or(0)
    }
}

/// One of HDT's counters.
struct HdtDef {
    label: &'static str,
    /// Its cards: one of them known in the player's deck makes it show.
    cards: &'static [&'static str],
    value: fn(&Ctx) -> Option<Count>,
    /// For the opponent: shown once the value reaches this, if their class could have
    /// its cards (0: only shown for you, as HDT).
    opponent_from: i64,
    show: Show,
}

/// When a counter shows for you (HDT's rule for each).
#[derive(PartialEq)]
enum Show {
    /// When your deck has one of its cards.
    InDeck,
    /// That, or once it counts something, cards known or not. For the opponent, then,
    /// whatever their class: what it counts is their card at work.
    OrCounted,
    /// Only once it counts something (for the opponent too, whatever their class).
    Counted,
}

fn has_race(c: &Card, race: &str) -> bool {
    c.races.iter().any(|r| r == race || r == "ALL")
}

fn is_spell(c: &Card) -> bool {
    c.card_type.as_deref() == Some("SPELL")
}

/// HDT's counters beyond the classic ones above, with HDT's rules for each.
const HDT_DEFS: &[HdtDef] = &[
    HdtDef { label: "Invoked", cards: cc::GALAKROND, value: |x| count(x.game.player_tag(x.player, "INVOKE_COUNTER")), opponent_from: 1, show: Show::InDeck },
    HdtDef {
        label: "C'Thun",
        cards: cc::CTHUN,
        value: |x| {
            let (a, h) = (x.tag_anywhere("CTHUN_ATTACK_BUFF"), x.tag_anywhere("CTHUN_HEALTH_BUFF"));
            Some(Count { cards: Vec::new(), shown: format!("{}/{}", 6 + a, 6 + h), amount: a + h })
        },
        opponent_from: 3,
        show: Show::InDeck,
    },
    HdtDef {
        label: "C'Thun's powers",
        cards: cc::CTHUN_ABILITIES_TRIGGERED,
        value: |x| {
            let n = (1..=4).filter(|i| x.tag_anywhere(&format!("CTHUN_ABILITY{i}_USED")) > 0).count() as i64;
            Some(Count { cards: Vec::new(), shown: format!("{n}/4"), amount: n })
        },
        opponent_from: 1,
        show: Show::InDeck,
    },
    HdtDef { label: "Overloaded", cards: cc::OVERLOAD_THIS_GAME, value: |x| count(x.game.player_tag(x.player, "OVERLOAD_THIS_GAME")), opponent_from: 0, show: Show::InDeck },
    HdtDef {
        label: "Abyssal Curse",
        cards: cc::ABYSSAL_CURSE,
        // The curse sits in the cursed player's hand; it's its warlock's counter.
        value: |x| x.on_card(cc::ABYSSAL_CURSE_TOKEN, "TAG_SCRIPT_DATA_NUM_1", x.other()).and_then(count),
        opponent_from: 1,
        show: Show::OrCounted,
    },
    HdtDef {
        label: "Kil'jaeden",
        cards: cc::KILJAEDEN,
        value: |x| x.on_card(cc::KILJAEDEN_PORTAL, "TAG_SCRIPT_DATA_NUM_2", x.player).map(|n| Count { cards: Vec::new(), shown: format!("+{n}/+{n}"), amount: n.max(1) }),
        opponent_from: 1,
        show: Show::OrCounted,
    },
    HdtDef {
        label: "Golakka Depths",
        cards: cc::DIVE_THE_GOLAKKA_DEPTHS_BUFF,
        value: |x| x.on_card(cc::DIVE_GOLAKKA, "TAG_SCRIPT_DATA_NUM_1", x.player).filter(|&n| n > 0).map(|n| Count { cards: Vec::new(), shown: format!("+{n}/+{n}"), amount: n }),
        opponent_from: 1,
        show: Show::OrCounted,
    },
    HdtDef {
        label: "Moon Cycle",
        cards: cc::AVIANA_ELUNES_CHOSEN_TURN,
        value: |x| x.on_card(cc::MOON_CYCLE, "TAG_SCRIPT_DATA_NUM_1", x.player).map(|v| Count { cards: Vec::new(), shown: format!("{}/3", (3 - v).max(0)), amount: 1 }),
        opponent_from: 1,
        show: Show::OrCounted,
    },
    HdtDef {
        label: "Wheel of DEATH",
        cards: cc::WHEEL_OF_DEATH_TURNS,
        value: |x| x.on_card(cc::WHEEL_OF_DEATH_COUNTER, "TAG_SCRIPT_DATA_NUM_1", x.player).map(|n| Count { cards: Vec::new(), shown: format!("{n} turns"), amount: 1 }),
        opponent_from: 1,
        show: Show::OrCounted,
    },
    HdtDef { label: "Extra companions", cards: cc::EXTRA_ANIMAL_COMPANION, value: |x| count(x.tag_anywhere("4629")).filter(|c| c.amount > 0), opponent_from: 1, show: Show::OrCounted },
    HdtDef { label: "Leyline effect", cards: cc::LEYLINE_EFFECT_INCREASE, value: |x| count(x.tag_anywhere("4288")).filter(|c| c.amount > 0), opponent_from: 1, show: Show::OrCounted },
    HdtDef { label: "Leyline triggers", cards: cc::LEYLINE_EXTRA_TRIGGER, value: |x| count(x.tag_anywhere("4283")).filter(|c| c.amount > 0), opponent_from: 1, show: Show::OrCounted },
    HdtDef {
        label: "Asteroid damage",
        cards: cc::ASTEROID_EXTRA_DAMAGE,
        value: |x| Some(x.tag_anywhere("3559")).filter(|&n| n > 0).map(|n| Count { cards: Vec::new(), shown: (2 + n).to_string(), amount: n }),
        opponent_from: 1,
        show: Show::OrCounted,
    },
    HdtDef {
        label: "Holy spells",
        cards: cc::HOLY_SPELLS_PLAYED,
        value: |x| count(x.played().filter(|(_, _, c)| is_spell(c) && c.spell_school.as_deref() == Some("HOLY")).count() as i64),
        opponent_from: 1,
        show: Show::InDeck,
    },
    HdtDef {
        label: "5+ Cost spells",
        cards: cc::EXPENSIVE_SPELLS_PLAYED,
        value: |x| count(x.played().filter(|(_, _, c)| is_spell(c) && c.cost >= 5).count() as i64),
        opponent_from: 0,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Paladin cards",
        cards: cc::PALADIN_CARDS_PLAYED,
        value: |x| count(x.played().filter(|(_, _, c)| c.has_class("PALADIN")).count() as i64),
        opponent_from: 1,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Played this turn",
        cards: cc::CARDS_PLAYED_THIS_TURN,
        value: |x| count(x.played().filter(|(t, _, _)| *t == x.game.turn).count() as i64),
        opponent_from: 0,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Not from your deck",
        cards: cc::CARDS_THAT_DIDNT_START_IN_DECK_PLAYED,
        value: |x| count(x.played().filter(|(_, id, _)| x.entity(*id).is_some_and(|e| !e.is_starting_deck_card())).count() as i64),
        opponent_from: 0,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Dragons played",
        cards: cc::PLAYED_DRAGONS,
        value: |x| count(x.played().filter(|(_, _, c)| c.card_type.as_deref() == Some("MINION") && has_race(c, "DRAGON")).count() as i64),
        opponent_from: 2,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Minion types",
        cards: cc::MINION_TYPES_PLAYED_THIS_GAME,
        value: |x| {
            let minions: Vec<&Card> = x.played().map(|(_, _, c)| c).filter(|c| c.card_type.as_deref() == Some("MINION")).collect();
            let types: HashSet<&str> = minions.iter().flat_map(|c| c.races.iter().map(String::as_str)).filter(|r| *r != "ALL").collect();
            // An Amalgam (every type) fills one type not played yet.
            let wild = minions.iter().filter(|c| c.races.iter().any(|r| r == "ALL")).count();
            let n = (types.len() + wild).min(13) as i64;
            count(n)
        },
        opponent_from: 2,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Pogo-Hopper",
        cards: cc::POGO_HOPPER,
        value: |x| {
            let n = x.played().filter(|(_, _, c)| cc::POGO_HOPPER_CARD.contains(&c.id.as_str())).count() as i64;
            Some(Count { cards: Vec::new(), shown: format!("{0}/{0}", 1 + 2 * n), amount: n })
        },
        opponent_from: 1,
        show: Show::OrCounted,
    },
    HdtDef {
        label: "Chaotic Tendril",
        cards: cc::CHAOTIC_TENDRIL,
        value: |x| {
            let n = x.played().filter(|(_, _, c)| cc::CHAOTIC_TENDRIL_CARD.contains(&c.id.as_str())).count() as i64;
            Some(Count { cards: Vec::new(), shown: format!("({})", (n + 1).min(10)), amount: n })
        },
        opponent_from: 1,
        show: Show::OrCounted,
    },
    HdtDef {
        label: "Void Souls",
        cards: cc::VOID_SOUL,
        value: |x| count(x.played().filter(|(_, _, c)| cc::VOID_SOUL_CARD.contains(&c.id.as_str())).count() as i64),
        opponent_from: 1,
        show: Show::OrCounted,
    },
    HdtDef {
        label: "Discovers",
        cards: cc::DISCOVERS_THIS_GAME,
        value: |x| count(x.played().filter(|(_, _, c)| c.mechanics.iter().any(|m| m == "DISCOVER")).count() as i64),
        opponent_from: 2,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Played for (2)",
        cards: cc::CARDS_PLAYED_FOR2_MANA,
        value: |x| count(x.played().filter(|(_, id, _)| x.entity(*id).is_some_and(|e| e.int_tag("COST") == 2)).count() as i64),
        opponent_from: 3,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Mana on minions",
        cards: cc::MANA_SPENT_ON_MINIONS_THIS_GAME,
        value: |x| {
            let n: i64 = x.played().filter(|(_, _, c)| c.card_type.as_deref() == Some("MINION")).map(|(_, id, c)| x.entity(id).map_or(i64::from(c.cost), |e| e.int_tag("COST"))).sum();
            Some(Count { cards: Vec::new(), shown: format!("{}/30", n.min(30)), amount: n })
        },
        opponent_from: 21,
        show: Show::InDeck,
    },
    HdtDef { label: "Beasts summoned", cards: cc::BEASTS_SUMMONED_THIS_GAME, value: |x| count(x.summoned().filter(|c| has_race(c, "BEAST")).count() as i64), opponent_from: 0, show: Show::InDeck },
    HdtDef { label: "Dragons summoned", cards: cc::SUMMONED_DRAGONS, value: |x| count(x.summoned().filter(|c| has_race(c, "DRAGON")).count() as i64), opponent_from: 2, show: Show::InDeck },
    HdtDef {
        label: "Deathrattles summoned",
        cards: cc::DEATHRATTLE_MINIONS_SUMMONED_THIS_GAME,
        value: |x| count(x.summoned().filter(|c| c.mechanics.iter().any(|m| m == "DEATHRATTLE")).count() as i64),
        opponent_from: 5,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Cards drawn",
        cards: cc::CARDS_DRAWN_THIS_GAME,
        value: |x| count(x.moves().filter(|(_, id, from, to)| *from == "DECK" && *to == "HAND" && x.mine(*id)).count() as i64),
        opponent_from: 0,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Drawn this turn",
        cards: cc::CARDS_DRAWN_THIS_TURN,
        value: |x| count(x.moves().filter(|(t, id, from, to)| *t == x.game.turn && *from == "DECK" && *to == "HAND" && x.mine(*id)).count() as i64),
        opponent_from: 0,
        show: Show::InDeck,
    },
    HdtDef { label: "All minions died", cards: cc::MINIONS_DIED_THIS_GAME, value: |x| count(x.died(false).count() as i64), opponent_from: 0, show: Show::InDeck },
    HdtDef {
        label: "Died this turn",
        cards: cc::MINIONS_DIED_THIS_TURN,
        value: |x| count(x.died(false).filter(|(t, _)| *t == x.game.turn).count() as i64),
        opponent_from: 0,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Elwynn Boars died",
        cards: cc::ELWYNN_BOAR,
        value: |x| count(x.died(true).filter(|(_, c)| cc::ELWYNN_BOAR_CARD.contains(&c.id.as_str())).count() as i64),
        opponent_from: 1,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Archmages died",
        cards: cc::CAPTURED_ARCHMAGE,
        value: |x| count(x.died(true).filter(|(_, c)| cc::CAPTURED_ARCHMAGE_CARD.contains(&c.id.as_str())).count() as i64),
        opponent_from: 1,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Ysondre died",
        cards: cc::YSONDRE,
        value: |x| count(x.died(true).filter(|(_, c)| cc::YSONDRE_CARD.contains(&c.id.as_str())).count() as i64),
        opponent_from: 1,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Astral Automaton",
        cards: cc::ASTRAL_AUTOMATON,
        value: |x| {
            let n = x.entered(cc::DEFENSE_MATRIX);
            Some(Count { cards: Vec::new(), shown: format!("{}/{}", n + 1, n + 2), amount: n })
        },
        opponent_from: 1,
        show: Show::OrCounted,
    },
    HdtDef {
        label: "Jade Display",
        cards: cc::JADE_DISPLAY,
        value: |x| {
            let n = x.entered(cc::JADE_SALES);
            let base = cc::JADE_DISPLAY_CARD.first().and_then(|id| x.db.get(id)).and_then(|c| c.attack).unwrap_or(1);
            Some(Count { cards: Vec::new(), shown: format!("{0}/{0}", base + n), amount: n })
        },
        opponent_from: 1,
        show: Show::OrCounted,
    },
    HdtDef {
        label: "Libram discount",
        cards: cc::LIBRAM_COST_REDUCTION,
        value: |x| count(x.entered(cc::ALDOR_ATTENDANT_E) + 2 * x.entered(cc::ALDOR_TRUTHSEEKER_E) + x.entered(cc::INTERSTELLAR_LIBRAM_E)).filter(|c| c.amount > 0),
        opponent_from: 1,
        show: Show::OrCounted,
    },
    HdtDef {
        label: "Silver Hand Recruits",
        cards: cc::SILVER_HAND_RECRUIT_BUFF,
        value: |x| {
            let both = x.entered(cc::EMBOLDENED);
            let (a, h) = (both + x.entered(cc::RECRUITS_MIGHT), both + x.entered(cc::RECRUITS_RESILIENCE));
            (a + h > 0).then(|| Count { cards: Vec::new(), shown: format!("+{a}/+{h}"), amount: a + h })
        },
        opponent_from: 1,
        show: Show::OrCounted,
    },
    HdtDef { label: "Leyline discount", cards: cc::LEYLINE_COST_REDUCTION, value: |x| count(x.entered(cc::UNBLOCK_LEYLINE)).filter(|c| c.amount > 0), opponent_from: 1, show: Show::OrCounted },
    HdtDef {
        label: "Attacks",
        cards: cc::FRIENDLY_ATTACKS_THIS_GAME,
        value: |x| count(x.game.events.iter().filter(|e| matches!(e, Event::Attack { attacker, .. } if x.mine(*attacker))).count() as i64),
        opponent_from: 0,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Infest the Scullery",
        cards: cc::INFEST_THE_SCULLERY,
        value: |x| {
            let hero_attacks = x
                .game
                .events
                .iter()
                .filter(|e| matches!(e, Event::Attack { attacker, .. } if x.mine(*attacker) && x.entity(*attacker).is_some_and(|a| a.card_type() == "HERO")))
                .count() as i64;
            Some(Count { cards: Vec::new(), shown: format!("{}-Cost", (2 + hero_attacks).min(10)), amount: hero_attacks })
        },
        opponent_from: 1,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Elemental streak",
        cards: cc::ELEMENTAL_TURN_SEQUENCE,
        value: |x| {
            let turns: HashSet<u32> =
                x.played().filter(|(_, _, c)| c.card_type.as_deref() == Some("MINION") && has_race(c, "ELEMENTAL")).map(|(t, _, _)| t).collect();
            // Your turns are every other one; this turn counts once an Elemental is played.
            let mut t = x.game.turn;
            if !turns.contains(&t) {
                t = t.saturating_sub(if x.game.current_player == Some(x.player) { 2 } else { 1 });
            }
            let mut n = 0;
            while t > 0 && turns.contains(&t) {
                n += 1;
                t = t.saturating_sub(2);
            }
            count(n)
        },
        opponent_from: 3,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Spells on your side",
        cards: cc::SPELLS_PLAYED_IN_CHARACTERS,
        value: |x| {
            let on_mine = x.game.events.iter().filter(|e| match e {
                Event::Played { player, entity, target: Some(t), .. } => *player == x.player && x.card_of(*entity).is_some_and(is_spell) && x.mine(*t),
                _ => false,
            });
            count(on_mine.count() as i64)
        },
        opponent_from: 1,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Fatigue",
        cards: cc::FATIGUE,
        value: |x| Some(Count { cards: Vec::new(), shown: (x.game.player_tag(x.player, "FATIGUE") + 1).to_string(), amount: x.game.player_tag(x.player, "FATIGUE") }),
        opponent_from: 1,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Blood runes",
        cards: cc::BLOOD_RUNES_PLAYED,
        value: |x| count(x.played().filter_map(|(_, _, c)| c.rune_cost.as_ref().map(|r| r.blood)).sum()),
        opponent_from: 6,
        show: Show::InDeck,
    },
    HdtDef { label: "Imbued", cards: cc::IMBUE, value: |x| count(x.tag_anywhere("3527")).filter(|c| c.amount > 0), opponent_from: 1, show: Show::OrCounted },
    HdtDef {
        label: "Rafaams played",
        cards: cc::TIMETHIEF_RAFAAM,
        value: |x| {
            let distinct: HashSet<&str> = x.played().filter(|(_, _, c)| cc::TIMETHIEF_RAFAAM.contains(&c.id.as_str())).map(|(_, _, c)| c.id.as_str()).collect();
            count(distinct.len() as i64)
        },
        opponent_from: 1,
        show: Show::OrCounted,
    },
    HdtDef {
        label: "Protoss discount",
        cards: cc::PROTOSS_MINION_COST_REDUCTION,
        value: |x| count(x.entered(&x.enchantments(cc::PROTOSS_MINION_COST_REDUCTION))).filter(|c| c.amount > 0),
        opponent_from: 1,
        show: Show::OrCounted,
    },
    HdtDef {
        label: "Protoss spells",
        cards: cc::COLOSSUS,
        value: |x| count(x.played().filter(|(_, id, c)| is_spell(c) && x.entity(*id).is_some_and(|e| e.int_tag("PROTOSS") > 0)).count() as i64),
        opponent_from: 2,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Tyrande",
        cards: cc::TYRANDE_SPELLS_PLAYED,
        value: |x| {
            let pull = x.enchantments(cc::TYRANDE_SPELLS_PLAYED);
            x.game
                .entities
                .values()
                .filter(|e| e.zone() == "PLAY" && e.controller() == Some(x.player) && e.card_id.as_deref().is_some_and(|c| pull.contains(&c)))
                .map(|e| e.int_tag("TAG_SCRIPT_DATA_NUM_1"))
                .max()
                .map(|n| Count { cards: Vec::new(), shown: format!("{n}/3"), amount: 1 })
        },
        opponent_from: 1,
        show: Show::OrCounted,
    },
    HdtDef {
        label: "Ceaseless Expanse",
        cards: cc::THE_CEASELESS_EXPANSE,
        // Each card drawn, played or destroyed (either side) makes it cost (1) less.
        value: |x| {
            let drawn = x.moves().filter(|(_, _, from, to)| *from == "DECK" && *to == "HAND").count();
            let played = x.game.events.iter().filter(|e| matches!(e, Event::Played { .. })).count();
            let destroyed = x.moves().filter(|(_, _, from, to)| *from == "PLAY" && *to == "GRAVEYARD").count();
            count((drawn + played + destroyed) as i64)
        },
        opponent_from: 0,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Anachronos",
        cards: cc::ANACHRONOS_TURN,
        // While its Time Travel is on: the turns gone by of the two, and the minions
        // it sent away (out of play the turn it began, and still away).
        value: |x| {
            let (id, time_travel) = x
                .game
                .entities
                .iter()
                .filter(|(_, e)| e.controller() == Some(x.player) && e.zone() == "PLAY" && e.card_id.as_deref() == Some("RLK_919e"))
                .max_by_key(|(id, _)| **id)?;
            let began = x.moves().find(|(_, e, _, to)| e == id && *to == "PLAY").map(|(turn, ..)| turn);
            let away = x
                .moves()
                .filter(|(turn, _, from, to)| Some(*turn) == began && *from == "PLAY" && *to == "SETASIDE")
                .filter_map(|(_, e, _, _)| x.entity(e))
                .filter(|e| e.zone() == "SETASIDE" && e.card_type() == "MINION")
                .filter_map(|e| e.card_id.clone())
                .collect();
            Some(Count { cards: away, shown: format!("{} / 2", time_travel.int_tag("TAG_SCRIPT_DATA_NUM_2")), amount: 1 })
        },
        opponent_from: 1,
        show: Show::Counted,
    },
    HdtDef {
        label: "Ashalon",
        cards: cc::ASHALON_RIDGE_GUARDIAN,
        // The two Adaptations every minion you play gets from now on, kept on its
        // Perfect Evolution as two card numbers. Shown as its picture, the Adaptations
        // on hover (as HDT).
        value: |x| {
            let mut evolutions: Vec<(&u32, &Entity)> =
                x.game.entities.iter().filter(|(_, e)| e.controller() == Some(x.player) && e.card_id.as_deref() == Some("TLC_229t14e")).collect();
            evolutions.sort_by_key(|(id, _)| **id);
            let mut adapts: Vec<String> = Vec::new();
            for (_, e) in evolutions {
                for tag in ["TAG_SCRIPT_DATA_NUM_1", "TAG_SCRIPT_DATA_NUM_2"] {
                    let card = u32::try_from(e.int_tag(tag)).ok().filter(|&dbf| dbf > 0).and_then(|dbf| x.db.by_dbf(dbf));
                    if let Some(c) = card.filter(|c| !adapts.contains(&c.id)) {
                        adapts.push(c.id.clone());
                    }
                }
            }
            let n = adapts.len() as i64;
            Some(Count { cards: adapts, shown: String::new(), amount: n })
        },
        opponent_from: 1,
        show: Show::Counted,
    },
    HdtDef { label: "Animal Companion", cards: cc::ANIMAL_COMPANION, value: animal_companions, opponent_from: 1, show: Show::Counted },
    HdtDef {
        label: "Damage on your turns",
        cards: cc::SELF_DAMAGE,
        value: |x| count(x.game.self_damage.get(x.player as usize).copied().unwrap_or(0)),
        opponent_from: 8,
        show: Show::InDeck,
    },
    HdtDef {
        label: "Deathwing discount",
        cards: cc::DEATHWING_DISCOUNT,
        // Each Ultraxion leaves an enchantment with what it took off Deathwing.
        value: |x| {
            let off: i64 = x
                .game
                .entities
                .values()
                .filter(|e| e.controller() == Some(x.player) && e.card_id.as_deref() == Some("CATA_497e"))
                .map(|e| e.int_tag("TAG_SCRIPT_DATA_NUM_1").max(0))
                .sum();
            Some(Count { cards: Vec::new(), shown: format!("-{off}"), amount: off })
        },
        opponent_from: 1,
        show: Show::Counted,
    },
];

/// The cards that make future Animal Companions random Beasts costing more: Tame Pet
/// and Migrating Elekk (1 more), Roam Free (2).
const COMPANION_UPGRADES: [(&str, i64); 3] = [("MEND_300", 1), ("MEND_303", 1), ("MEND_307", 2)];

/// What the next Animal Companion costs, once one of those has made it more than (3),
/// and the Beasts it can be. For you the game writes the three on the card that
/// upgraded them; for the opponent it's worked out from what they played, and the
/// Beasts are those of that cost they've summoned.
fn animal_companions(x: &Ctx) -> Option<Count> {
    let mut best: Option<(i64, Vec<String>)> = None;
    for e in x.game.entities.values() {
        let upgrader = e.card_id.as_deref().is_some_and(|c| COMPANION_UPGRADES.iter().any(|(u, _)| *u == c));
        if !upgrader || e.controller() != Some(x.player) {
            continue;
        }
        let three: Vec<&Card> = ["HIDDEN_SCRIPT_DATA_4", "HIDDEN_SCRIPT_DATA_5", "HIDDEN_SCRIPT_DATA_6"]
            .iter()
            .filter_map(|t| u32::try_from(e.int_tag(t)).ok().filter(|&dbf| dbf > 0).and_then(|dbf| x.db.by_dbf(dbf)))
            .collect();
        let cost = three.iter().map(|c| i64::from(c.cost)).max().unwrap_or(0);
        if !three.is_empty() && best.as_ref().is_none_or(|(b, _)| cost > *b) {
            best = Some((cost, three.iter().map(|c| c.id.clone()).collect()));
        }
    }
    let played: i64 = x.played().filter_map(|(_, _, c)| COMPANION_UPGRADES.iter().find(|(u, _)| *u == c.id).map(|(_, more)| *more)).sum();
    let (cost, beasts) = match best {
        Some(known) => known,
        None => {
            let cost = (3 + played).min(10);
            let mut beasts: Vec<String> = Vec::new();
            let summoned = x
                .moves()
                .filter(|(_, id, from, to)| *to == "PLAY" && *from != "PLAY" && x.mine(*id))
                .filter_map(|(_, id, _, _)| x.card_of(id))
                .filter(|c| !c.collectible && i64::from(c.cost) == cost && has_race(c, "BEAST"));
            for c in summoned {
                if !beasts.contains(&c.id) {
                    beasts.push(c.id.clone());
                }
            }
            (cost, beasts)
        }
    };
    (cost > 3).then(|| Count { cards: beasts, shown: format!("({cost})"), amount: cost - 3 })
}


/// HDT's counters for one player: yours when your deck has their cards (or, for some,
/// once they count something); the opponent's once they count enough and their class
/// could have the cards.
fn hdt_counters(game: &Game, db: &CardDb, player: u32, cards: &[&str], class: &str) -> Vec<Counter> {
    let x = Ctx { game, db, player };
    let mine = game.local_player == Some(player);
    let known: HashSet<&str> = cards.iter().copied().collect();
    let known_names: HashSet<&str> = cards.iter().filter_map(|id| db.get(id)).map(|c| c.name.as_str()).collect();
    let is_known = |id: &str| known.contains(id) || db.get(id).is_some_and(|c| c.collectible && known_names.contains(c.name.as_str()));
    HDT_DEFS
        .iter()
        .filter_map(|d| {
            let value = (d.value)(&x);
            let in_deck: Vec<&str> = d.cards.iter().copied().filter(|id| is_known(id)).collect();
            let counted = value.as_ref().is_some_and(|v| v.amount > 0);
            let shown = if mine {
                match d.show {
                    Show::InDeck => !in_deck.is_empty(),
                    Show::OrCounted => !in_deck.is_empty() || counted,
                    Show::Counted => counted,
                }
            } else {
                let their_class = d.show != Show::InDeck
                    || d.cards.iter().any(|id| db.get(id).is_some_and(|c| c.collectible && (c.has_class(class) || c.card_class.as_deref() == Some("NEUTRAL"))));
                d.opponent_from > 0 && value.as_ref().is_some_and(|v| v.amount >= d.opponent_from) && their_class
            };
            if !shown {
                return None;
            }
            let value = value.unwrap_or(Count { cards: Vec::new(), shown: "0".into(), amount: 0 });
            let icon = in_deck.first().copied().or_else(|| d.cards.iter().copied().find(|id| db.get(id).is_some_and(|c| c.collectible)));
            let related = if !value.cards.is_empty() { value.cards } else { in_deck.iter().map(|s| s.to_string()).collect() };
            Some(Counter { label: d.label, title: String::new(), value: value.shown, icon: icon.map(str::to_string), related })
        })
        .collect()
}

/// Battlegrounds counters, the ones HDT shows there: buffs and sizes the game keeps
/// for you, mostly on hidden "[DNT]" enchantments on your player (two numbers each,
/// attack and health) or as values on your player. Each shows once it matters: a value
/// above the usual, and for some a card on your board that uses it. Each has the card
/// it's about as its icon, and the cards that use it to show on hover.
fn bg_counters(game: &Game, db: &CardDb, player: u32) -> Vec<Counter> {
    let mut out = Vec::new();
    let mut add = |label: &'static str, value: String, icon: &str, related: &[&str]| {
        out.push(Counter { label, title: String::new(), value, icon: Some(icon.to_string()), related: related.iter().map(|s| s.to_string()).collect() });
    };
    let mine = |e: &Entity| e.controller() == Some(player);
    let in_play = |e: &Entity| mine(e) && e.zone() == "PLAY";
    let minions = |zone: &'static str| game.entities.values().filter(move |e| mine(e) && e.zone() == zone && e.card_type() == "MINION");
    let races = |e: &Entity| e.card_id.as_deref().and_then(|id| db.get(id)).map_or(&[][..], |c| c.races.as_slice());
    // Any of these cards (or their golden versions) on your board.
    let on_board = |ids: &[&str]| minions("PLAY").any(|e| e.card_id.as_deref().is_some_and(|id| ids.contains(&db.bg_normal_id(id))));
    let stats = |id: &str, fallback: (i64, i64)| db.get(id).map_or(fallback, |c| (c.attack.unwrap_or(fallback.0), c.health.unwrap_or(fallback.1)));
    let enchant = |card: &str| bg_enchant(game, player, card);
    let kept = |tag: &str| bg_kept(game, player, tag);
    let plus = |a: i64, h: i64| format!("+{a} / +{h}");

    // The next Ancestral Automaton: +3/+2 for each one summoned before it.
    let base = stats("BG_TTN_401", (3, 4));
    let (n, _) = enchant("BG_TTN_401pe");
    let (a, h) = (base.0 + 3 * n, base.1 + 2 * n);
    // A magnetized Auto Assembler is only its enchantment on the minion it's on.
    let sources = ["BG30_MagicItem_303", "BG32_172", "BG32_172_G", "BG32_172e", "BG32_172_Ge"];
    let assembler = game.entities.values().any(|e| in_play(e) && e.card_id.as_deref().is_some_and(|id| sources.contains(&id)));
    if (a > base.0 || h > base.1) && assembler {
        add("Ancestral Automaton", format!("{a} / {h}"), "BG_TTN_401", &["BG_TTN_401", "BG32_172", "BG30_MagicItem_303"]);
    }

    // The size of the next Beetle.
    let beetle = ["BG28_603t", "BG31_803", "BG31_801", "BG31_809", "BG31_808", "BG31_807", "BG32_204"];
    let base = stats("BG28_603t", (1, 1));
    let (n1, n2) = enchant("BG31_808pe");
    let (a, h) = (base.0 + n1, base.1 + n2);
    if (a > base.0 || h > base.1) && on_board(&beetle) {
        add("Beetle", format!("{a} / {h}"), "BG28_603t", &beetle);
    }

    let (a, h) = enchant("BG34_689e2");
    if a > 0 || h > 0 {
        add("Blood Gem Barrage", plus(a, h), "BG34_689", &["BG34_689", "BG34_683", "BG34_682"]);
    }

    // What a Blood Gem gives (+1/+1 to begin with).
    let (a, h) = ((kept("BACON_BLOODGEMBUFFATKVALUE") + 1).max(1), (kept("BACON_BLOODGEMBUFFHEALTHVALUE") + 1).max(1));
    let quillboar = minions("PLAY").chain(minions("HAND")).any(|e| {
        let r = races(e);
        r.iter().any(|r| r == "QUILBOAR") && !r.iter().any(|r| r == "ALL")
    });
    if a > 3 || h > 3 || quillboar {
        add("Blood Gem", plus(a, h), "BG20_GEM", &["BG20_GEM", "BG31_320", "BG31_893", "BG30_123", "BG33_885", "BG23_017"]);
    }

    // The Deity's size (it's on your player as its whole size), once it's big or you
    // have Aberrations for it. Its icon is the Deity of this game.
    let (a, h) = (game.player_tag(player, "BACON_OLD_GOD_ATTACK"), game.player_tag(player, "BACON_OLD_GOD_HEALTH"));
    let aberrations = minions("PLAY")
        .filter(|e| races(e).iter().any(|r| r == "ABERRATION" || r == "ALL") || matches!(e.tag("CARDRACE"), Some("ABERRATION" | "ALL")))
        .count();
    if a >= 25 || h >= 25 || ((a > 0 || h > 0) && aberrations >= 3) {
        let sigil = game.entities.values().find(|e| mine(e) && e.card_id.as_deref() == Some("BG_OldGod") && e.zone() != "REMOVEDFROMGAME");
        let lobby = game.entities.values().find(|e| e.card_type() == "GAME").map(|e| e.int_tag("BACON_GLOBAL_OLD_GOD_DBID"));
        let deity = [sigil.map(|e| e.int_tag("BACON_EVOLUTION_CARD_ID")), lobby]
            .into_iter()
            .flatten()
            .find_map(|dbf| db.by_dbf(u32::try_from(dbf).ok()?))
            .map_or("TB_BaconShop_HP_041l", |c| c.id.as_str());
        let related = ["BG36_110", "BG36_113", "BG36_108", "BG36_099", "BG36_106", "BG36_318", "BG36_109", "BGFYM_005", "BG36_111", "BG36_371"];
        add("Deity", format!("{a} / {h}"), deity, &related);
    }

    let (a, h) = (kept("BACON_ELEMENTAL_BUFFATKVALUE").max(0), kept("BACON_ELEMENTAL_BUFFHEALTHVALUE").max(0));
    if a > 0 || h > 0 {
        add("Elemental stats", plus(a, h), "BG32_841", &["BG32_841", "BG32_842"]);
    }

    // Elementals in the Tavern: the shop buff, and Nomi Sticker's (the same to both).
    let (shop_a, shop_h) = enchant("BG_ShopBuff_Elemental");
    let (nomi, _) = enchant("BG30_MagicItem_544pe");
    let (a, h) = (shop_a + nomi, shop_h + nomi);
    if a > 1 || h > 1 {
        add("Tavern Elementals", plus(a.max(1), h.max(1)), "BGS_104", &["BGS_104", "BG21_020", "BG26_162", "BG28_707", "BG31_815", "BG32_843", "BG32_814"]);
    }

    // The next Eternal Knight: +1/+1 for each one that died, while Eternal Summoner can
    // bring one back.
    let base = stats("BG25_008", (4, 2));
    let (n, _) = enchant("BG25_008pe");
    if n > 0 && on_board(&["BG25_009"]) {
        add("Eternal Knight", format!("{} / {}", base.0 + n, base.1 + n), "BG25_008", &["BG25_008", "BG25_009"]);
    }

    let n = kept("BACON_FREE_REFRESH_COUNT");
    if n > 0 {
        add("Free refreshes", n.to_string(), "BGS_116", &["BGS_116", "BG34_697", "BG28_827", "BG35_601"]);
    }

    // Gold next turn: what's sure (extra gold, Accord-o-Tron), and with Overconfidence
    // what a win would add (3 each).
    let sure = kept("BACON_PLAYER_EXTRA_GOLD_NEXT_TURN").max(0);
    let overconfident = game.entities.values().filter(|e| in_play(e) && e.card_id.as_deref() == Some("BG28_884e")).count() as i64;
    let accord: i64 = game
        .entities
        .values()
        .filter(|e| in_play(e))
        .map(|e| match e.card_id.as_deref() {
            Some("BG26_147") => 1,
            Some("BG26_147_G") => 2,
            Some("BG26_147e") if e.tag("ATTACHED").and_then(|h| game.entities.get(&h.parse().ok()?)).is_some_and(|h| h.zone() == "PLAY") => {
                e.int_tag("TAG_SCRIPT_DATA_NUM_1")
            }
            _ => 0,
        })
        .sum();
    if sure > 0 || overconfident > 0 || accord > 0 {
        let s = sure + accord;
        let value = if overconfident > 0 { format!("+{s} (+{})", s + 3 * overconfident) } else { format!("+{s}") };
        add("Gold next turn", value, "BG28_800", &["BG26_135", "BG28_884", "BG31_825", "BG26_147", "BG26_812", "BG28_800", "BG36_509"]);
    }

    let n = kept("BACON_FODDERS_IN_REFRESH");
    if n > 0 {
        add("Demon Fodder next refresh", n.to_string(), "BG35_150t", &["BG35_150t", "BG35_150", "BG35_151", "BG35_155"]);
    }

    // Tavern spells cast, for the Nagas that get stronger every third one.
    let nagas = ["BG31_924", "BG31_928", "BG31_925", "BG31_035"];
    let n = kept("3809");
    if n > 1 && on_board(&nagas) {
        add("Spells for Nagas", format!("{}  ({}/3)", 1 + n / 3, n % 3), "BG31_924", &nagas);
    }

    let (a, h) = enchant("BG34_854pe");
    if a > 0 || h > 0 {
        add("Tavern minion buff", plus(a, h), "BG34_856", &["BG34_650", "BG34_856", "BG34_865", "BG34_641", "BG34_444"]);
    }

    // What Tavern spells give on top (kept on your player only).
    let (a, h) = (game.player_tag(player, "TAVERN_SPELL_ATTACK_INCREASE"), game.player_tag(player, "TAVERN_SPELL_HEALTH_INCREASE"));
    if a > 1 || h > 1 {
        add("Tavern spells", plus(a, h), "BG28_168", &["BG32_237", "BG33_924", "BG32_860", "BG35_341", "BG32_880", "BG32_341", "BG32_835", "BG32_821"]);
    }

    let (a, h) = enchant("BG25_011pe");
    let undead = minions("PLAY").any(|e| races(e).iter().any(|r| r == "UNDEAD" || r == "ALL"));
    if (a > 0 || h > 0) && undead {
        let value = if h > 0 { plus(a, h) } else { format!("+{a}") };
        add("Undead", value, "BG25_011", &["BG25_011", "BG25_007", "BG33_323", "BG34_690", "BG27_029", "BG28_604", "BG34_692"]);
    }

    let (a, h) = enchant("BG34_170e");
    if a > 0 || h > 0 {
        add("Volumizers", plus(a, h), "BG34_170t", &["BG34_170t3", "BG34_170t", "BG34_170t2", "BG34_170", "BG34_171", "BG34_173"]);
    }

    let (a, h) = enchant("BG34_402pe");
    if a > 0 || h > 0 {
        add("Whelps", plus(a, h), "BG34_630t", &["BG34_402", "BG34_630t", "BG33_924"]);
    }
    out
}

/// The newest entity matching `keep` (the latest copy the game made).
fn newest<'a>(game: &'a Game, keep: impl Fn(&Entity) -> bool) -> Option<&'a Entity> {
    game.entities.iter().filter(|(_, e)| keep(e)).max_by_key(|(id, _)| **id).map(|(_, e)| e)
}

/// The two numbers (attack, health) on `player`'s latest enchantment of this card.
fn bg_enchant(game: &Game, player: u32, card: &str) -> (i64, i64) {
    newest(game, |e| e.controller() == Some(player) && e.card_id.as_deref() == Some(card) && e.zone() != "SETASIDE")
        .map_or((0, 0), |e| (e.int_tag("TAG_SCRIPT_DATA_NUM_1"), e.int_tag("TAG_SCRIPT_DATA_NUM_2")))
}

/// A value the game keeps for `player`: on their player, or else on the latest of
/// their other cards that carries it (free refreshes are on the refresh button), not
/// counting set-aside copies.
fn bg_kept(game: &Game, player: u32, tag: &str) -> i64 {
    if let Some(v) = game.player_entity(player).and_then(|e| e.tag(tag)) {
        return v.parse().unwrap_or(0);
    }
    newest(game, |e| e.controller() == Some(player) && e.zone() != "SETASIDE" && e.tag(tag).is_some()).map_or(0, |e| e.int_tag(tag))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::power::parse_line;

    /// Like the Hunter game where Kobold Miner dug up Fool's Azerite: before it the
    /// next treasure is Common, after it Rare.
    #[test]
    fn excavate_shows_the_next_tier_and_its_treasures() {
        let db = CardDb::from_json(
            br#"[{"id":"WW_001","dbfId":1,"name":"Kobold Miner","cost":1,"text":"<b>Battlecry:</b> <b>Excavate</b> a treasure."},
                 {"id":"WW_001t","dbfId":2,"name":"Rock","rarity":"COMMON"},
                 {"id":"WW_001t3","dbfId":3,"name":"Fool's Azerite","rarity":"COMMON"},
                 {"id":"WW_001t3e","dbfId":4,"name":"Fool's Azerite","rarity":"COMMON"},
                 {"id":"WW_001t5","dbfId":5,"name":"Falling Stalactite","rarity":"RARE"}]"#,
        )
        .unwrap();
        fn feed(game: &mut Game, lines: &[&str]) {
            for l in lines {
                if let Some(ev) = parse_line(&format!("D 00:00:00.0 GameState.DebugPrintPower() - {l}")) {
                    game.apply(ev);
                }
            }
        }
        let mut game = Game::default();
        feed(
            &mut game,
            &[
                "CREATE_GAME",
                "    GameEntity EntityID=1",
                "    Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=1]",
                "    TAG_CHANGE Entity=2 tag=MAX_EXCAVATE_TIER value=2",
            ],
        );
        let excavate = |game: &Game| counters(game, &db, 1, &["WW_001"]).into_iter().find(|c| c.label == "Excavate Tier").unwrap();
        let before = excavate(&game);
        assert_eq!((before.value.as_str(), before.icon.as_deref()), ("Common", Some("WW_001")));
        assert_eq!(before.related, vec!["WW_001t3", "WW_001t"], "both common treasures, not the enchantment");

        feed(&mut game, &["TAG_CHANGE Entity=2 tag=CURRENT_EXCAVATE_TIER value=1"]);
        assert_eq!(excavate(&game).value, "Rare");
        feed(&mut game, &["TAG_CHANGE Entity=2 tag=CURRENT_EXCAVATE_TIER value=3"]);
        assert_eq!(excavate(&game).value, "Common", "no legendary treasure for this class: back to Common");
    }

    /// HDT's other counters, from a game as the log tells it: two cards drawn, a Holy
    /// spell played, a Beast summoned that then dies. Each shows for you because your
    /// deck has one of its cards; the opponent has none of these.
    #[test]
    fn hdt_counters_count_from_the_log() {
        let (giant, lightbot, knight, reska) =
            (cc::CARDS_DRAWN_THIS_GAME[0], cc::HOLY_SPELLS_PLAYED[0], cc::BEASTS_SUMMONED_THIS_GAME[0], cc::MINIONS_DIED_THIS_GAME[0]);
        let json = format!(
            r#"[{{"id":"HOLY1","dbfId":1,"name":"Holy Bolt","type":"SPELL","spellSchool":"HOLY","cost":1,"collectible":true}},
                {{"id":"BEAST1","dbfId":2,"name":"Boar","type":"MINION","races":["BEAST"],"cost":1,"collectible":true}},
                {{"id":"{giant}","dbfId":3,"name":"Giant","type":"MINION","collectible":true}},
                {{"id":"{lightbot}","dbfId":4,"name":"Lightbot","type":"MINION","collectible":true}},
                {{"id":"{knight}","dbfId":5,"name":"Knight","type":"MINION","collectible":true}},
                {{"id":"{reska}","dbfId":6,"name":"Reska","type":"MINION","collectible":true}}]"#
        );
        let db = CardDb::from_json(json.as_bytes()).unwrap();
        let mut game = Game::default();
        let lines = [
            "CREATE_GAME",
            "    GameEntity EntityID=1",
            "    Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=1]",
            "    Player EntityID=3 PlayerID=2 GameAccountId=[hi=2 lo=2]",
            "    FULL_ENTITY - Creating ID=11 CardID=HOLY1",
            "        tag=CONTROLLER value=1",
            "        tag=ZONE value=DECK",
            "    FULL_ENTITY - Creating ID=12 CardID=BEAST1",
            "        tag=CONTROLLER value=1",
            "        tag=ZONE value=DECK",
            "TAG_CHANGE Entity=1 tag=STEP value=MAIN_READY",
            "TAG_CHANGE Entity=1 tag=TURN value=3",
            "TAG_CHANGE Entity=11 tag=ZONE value=HAND",
            "TAG_CHANGE Entity=12 tag=ZONE value=HAND",
            "BLOCK_START BlockType=PLAY Entity=11 EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
            "    TAG_CHANGE Entity=11 tag=ZONE value=PLAY",
            "    TAG_CHANGE Entity=11 tag=ZONE value=GRAVEYARD",
            "BLOCK_END",
            "BLOCK_START BlockType=PLAY Entity=12 EffectCardId=x EffectIndex=0 Target=0 SubOption=-1",
            "    TAG_CHANGE Entity=12 tag=ZONE value=PLAY",
            "BLOCK_END",
            "TAG_CHANGE Entity=12 tag=ZONE value=GRAVEYARD",
        ];
        for l in lines {
            if let Some(ev) = parse_line(&format!("D 00:00:00.0 GameState.DebugPrintPower() - {l}")) {
                game.apply(ev);
            }
        }
        // (In a game, you're the player whose cards are shown in hand.)
        game.local_player = Some(1);
        let mine = counters(&game, &db, 1, &[giant, lightbot, knight, reska]);
        let value = |label: &str| mine.iter().find(|c| c.label == label).map(|c| c.value.clone());
        assert_eq!(value("Cards drawn").as_deref(), Some("2"), "{mine:?}");
        assert_eq!(value("Holy spells").as_deref(), Some("1"));
        assert_eq!(value("Beasts summoned").as_deref(), Some("1"));
        assert_eq!(value("All minions died").as_deref(), Some("1"));
        assert_eq!(value("Died this turn").as_deref(), None, "no card of its in the deck");
        assert_eq!(mine.iter().find(|c| c.label == "Cards drawn").and_then(|c| c.icon.as_deref()), Some(giant));
        let theirs = counters(&game, &db, 2, &[]);
        assert!(theirs.iter().all(|c| !["Cards drawn", "Beasts summoned"].contains(&c.label)), "{theirs:?}");
    }

    /// HDT's last five, from a game as the log tells it: Anachronos sends a minion away,
    /// Ashalon's two Adaptations, Tame Pet's companions for you and Roam Free's for the
    /// opponent, your hero hurt on your turn (and not on theirs), two Ultraxions.
    #[test]
    fn the_last_five_counters() {
        let db = CardDb::from_json(
            br#"[{"id":"RLK_919","dbfId":1,"name":"Anachronos","type":"MINION","cardClass":"PALADIN","cost":7,"collectible":true},
                 {"id":"ADAPT_A","dbfId":2,"name":"Massive","type":"SPELL"},
                 {"id":"ADAPT_B","dbfId":3,"name":"Poison Spit","type":"SPELL"},
                 {"id":"PET_1","dbfId":4,"name":"Pet One","type":"MINION","races":["BEAST"],"cost":4},
                 {"id":"PET_2","dbfId":5,"name":"Pet Two","type":"MINION","races":["BEAST"],"cost":4},
                 {"id":"PET_3","dbfId":6,"name":"Pet Three","type":"MINION","races":["BEAST"],"cost":4},
                 {"id":"BIG_PET","dbfId":7,"name":"Big Pet","type":"MINION","races":["BEAST"],"cost":5},
                 {"id":"MEND_307","dbfId":8,"name":"Roam Free","type":"SPELL","cardClass":"HUNTER","cost":7,"collectible":true},
                 {"id":"VAC_945","dbfId":9,"name":"Party Planner Vona","type":"MINION","cardClass":"WARLOCK","cost":6,"collectible":true},
                 {"id":"YETI","dbfId":10,"name":"Yeti","type":"MINION","cost":4,"collectible":true}]"#,
        )
        .unwrap();
        let card = |id: u32, card: &str, controller: u32, kind: &str, zone: &str, tags: &[&str]| {
            let mut lines = vec![
                format!("FULL_ENTITY - Creating ID={id} CardID={card}"),
                format!("    tag=CONTROLLER value={controller}"),
                format!("    tag=CARDTYPE value={kind}"),
                format!("    tag=ZONE value={zone}"),
            ];
            lines.extend(tags.iter().map(|t| format!("    {t}")));
            lines
        };
        let mut lines: Vec<String> = [
            "CREATE_GAME",
            "    GameEntity EntityID=1",
            "    Player EntityID=2 PlayerID=1 GameAccountId=[hi=1 lo=1]",
            "    Player EntityID=3 PlayerID=2 GameAccountId=[hi=2 lo=2]",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        lines.extend(card(4, "HERO_01", 1, "HERO", "PLAY", &[]));
        lines.extend(card(5, "HERO_02", 2, "HERO", "PLAY", &[]));
        lines.extend(card(20, "YETI", 1, "MINION", "PLAY", &[]));
        lines.extend(card(21, "YETI", 2, "MINION", "PLAY", &[]));
        for l in ["TAG_CHANGE Entity=1 tag=STEP value=MAIN_READY", "TAG_CHANGE Entity=1 tag=TURN value=5", "TAG_CHANGE Entity=2 tag=CURRENT_PLAYER value=1"] {
            lines.push(l.into());
        }
        // Anachronos: its Time Travel, both Yetis sent away.
        lines.extend(card(30, "RLK_919e", 1, "ENCHANTMENT", "PLAY", &["tag=TAG_SCRIPT_DATA_NUM_2 value=1"]));
        lines.push("TAG_CHANGE Entity=20 tag=ZONE value=SETASIDE".into());
        lines.push("TAG_CHANGE Entity=21 tag=ZONE value=SETASIDE".into());
        lines.extend(card(31, "TLC_229t14e", 1, "ENCHANTMENT", "PLAY", &["tag=TAG_SCRIPT_DATA_NUM_1 value=2", "tag=TAG_SCRIPT_DATA_NUM_2 value=3"]));
        lines.extend(card(32, "MEND_300", 1, "SPELL", "HAND", &["tag=HIDDEN_SCRIPT_DATA_4 value=4", "tag=HIDDEN_SCRIPT_DATA_5 value=5", "tag=HIDDEN_SCRIPT_DATA_6 value=6"]));
        lines.extend(card(33, "CATA_497e", 1, "ENCHANTMENT", "PLAY", &["tag=TAG_SCRIPT_DATA_NUM_1 value=4"]));
        lines.extend(card(34, "CATA_497e", 1, "ENCHANTMENT", "PLAY", &["tag=TAG_SCRIPT_DATA_NUM_1 value=2"]));
        lines.push("TAG_CHANGE Entity=4 tag=DAMAGE value=3".into());
        // The opponent's turn: Roam Free, then the Beast it summons; your hero hurt.
        lines.push("TAG_CHANGE Entity=3 tag=CURRENT_PLAYER value=1".into());
        lines.extend(card(40, "MEND_307", 2, "SPELL", "HAND", &[]));
        lines.push("BLOCK_START BlockType=PLAY Entity=40 EffectCardId=x EffectIndex=0 Target=0 SubOption=-1".into());
        lines.push("    TAG_CHANGE Entity=40 tag=ZONE value=PLAY".into());
        lines.extend(card(41, "BIG_PET", 2, "MINION", "PLAY", &[]));
        lines.push("BLOCK_END".into());
        lines.push("TAG_CHANGE Entity=4 tag=DAMAGE value=5".into());
        let mut game = Game::default();
        for l in &lines {
            if let Some(ev) = parse_line(&format!("D 00:00:00.0 GameState.DebugPrintPower() - {l}")) {
                game.apply(ev);
            }
        }
        game.local_player = Some(1);

        let mine = counters(&game, &db, 1, &["VAC_945"]);
        let get = |v: &[Counter], label: &str| v.iter().find(|c| c.label == label).cloned();
        let ana = get(&mine, "Anachronos").expect("Anachronos");
        assert_eq!((ana.title.as_str(), ana.value.as_str()), ("Anachronos", "1 / 2"), "named after the card");
        assert_eq!(ana.related, vec!["YETI", "YETI"], "both minions it sent away");
        let ash = get(&mine, "Ashalon").expect("Ashalon");
        assert_eq!((ash.value.as_str(), ash.related.clone()), ("", vec!["ADAPT_A".to_string(), "ADAPT_B".to_string()]));
        let pets = get(&mine, "Animal Companion").expect("companions");
        assert_eq!((pets.value.as_str(), pets.related.len()), ("(4)", 3));
        assert_eq!(get(&mine, "Damage on your turns").map(|c| c.value), Some("3".into()), "not the 2 on their turn");
        assert_eq!(get(&mine, "Deathwing discount").map(|c| c.value), Some("-6".into()));

        let theirs = counters(&game, &db, 2, &[]);
        let pets = get(&theirs, "Animal Companion").expect("their companions");
        assert_eq!((pets.value.as_str(), pets.related.clone()), ("(5)", vec!["BIG_PET".to_string()]), "{theirs:?}");
        assert!(get(&theirs, "Anachronos").is_none() && get(&theirs, "Deathwing discount").is_none(), "yours, not theirs");
    }

    /// Battlegrounds shows its own counters, for you only, each once it matters: here
    /// the Undead attack bonus and free refreshes, and Eternal Knight once Eternal
    /// Summoner (golden here) can bring one back. Not Constructed's counters, even when
    /// a minion's text mentions spells cast.
    #[test]
    fn battlegrounds_counters_like_hdt() {
        let db = CardDb::from_json(
            br#"[{"id":"BG25_008","dbfId":1,"name":"Eternal Knight","attack":4,"health":2,"races":["UNDEAD"]},
                 {"id":"BG25_009","dbfId":2,"name":"Eternal Summoner"},
                 {"id":"BG25_009_G","dbfId":3,"name":"Eternal Summoner","battlegroundsNormalDbfId":2},
                 {"id":"BG99_001","dbfId":4,"name":"Spell Fan","text":"+1 Attack for each spell you've cast this game."}]"#,
        )
        .unwrap();
        fn feed<S: AsRef<str>>(game: &mut Game, lines: &[S]) {
            for l in lines {
                if let Some(ev) = parse_line(&format!("D 00:00:00.0 GameState.DebugPrintPower() - {}", l.as_ref())) {
                    game.apply(ev);
                }
            }
        }
        let mut game = Game::default();
        feed(&mut game, &[
            "CREATE_GAME",
            "    GameEntity EntityID=1",
            "    Player EntityID=2 PlayerID=3 GameAccountId=[hi=5 lo=6]",
            "    Player EntityID=3 PlayerID=11 GameAccountId=[hi=0 lo=0]",
        ]);
        if let Some(ev) = parse_line("D 00:00:00.0 GameState.DebugPrintGame() - GameType=GT_BATTLEGROUNDS") {
            game.apply(ev);
        }
        let entity = |id: u32, card: &str, kind: &str, zone: &str, extra: &[&str]| {
            let mut lines = vec![
                format!("FULL_ENTITY - Creating ID={id} CardID={card}"),
                format!("    tag=CARDTYPE value={kind}"),
                "    tag=CONTROLLER value=3".to_string(),
                format!("    tag=ZONE value={zone}"),
            ];
            lines.extend(extra.iter().map(|t| format!("    {t}")));
            lines
        };
        let mut lines = Vec::new();
        lines.extend(entity(70, "BG25_011pe", "ENCHANTMENT", "PLAY", &["tag=TAG_SCRIPT_DATA_NUM_1 value=9"]));
        lines.extend(entity(71, "BG25_008pe", "ENCHANTMENT", "PLAY", &["tag=TAG_SCRIPT_DATA_NUM_1 value=15"]));
        lines.extend(entity(72, "BG25_008", "MINION", "PLAY", &[]));
        lines.extend(entity(73, "BG99_001", "MINION", "PLAY", &[]));
        lines.extend(entity(74, "TB_BaconShop_8p_Reroll_Button", "BATTLEGROUND_ACTION_BUTTON", "PLAY", &["tag=BACON_FREE_REFRESH_COUNT value=2"]));
        // A set-aside copy doesn't count.
        lines.extend(entity(75, "TB_BaconShop_8p_Reroll_Button", "BATTLEGROUND_ACTION_BUTTON", "SETASIDE", &["tag=BACON_FREE_REFRESH_COUNT value=5"]));
        lines.push("TAG_CHANGE Entity=2 tag=3809 value=7".into());
        feed(&mut game, &lines);
        let shown = |game: &Game, player| counters(game, &db, player, &["BG99_001"]).into_iter().map(|c| (c.label, c.value)).collect::<Vec<_>>();
        assert_eq!(shown(&game, 3), vec![("Free refreshes", "2".to_string()), ("Undead", "+9".to_string())], "no Nagas for the spells, no Summoner for the Knights");
        assert!(shown(&game, 11).is_empty(), "not for the opponent of the moment");

        feed(&mut game, &entity(76, "BG25_009_G", "MINION", "PLAY", &[]));
        assert!(shown(&game, 3).contains(&("Eternal Knight", "19 / 17".to_string())));
    }
}

/// Replays a real log (`HS_POWER_LOG`) and prints each game's counters at its end, and
/// how long working them out takes. Run by hand:
/// `HS_POWER_LOG=...\Power.log cargo test counters_on_a_real_log -- --ignored --nocapture`.
#[cfg(test)]
mod replay {
    use super::*;
    use crate::power::parse_line;

    #[test]
    #[ignore]
    fn counters_on_a_real_log() {
        let Ok(path) = std::env::var("HS_POWER_LOG") else { return };
        let db = CardDb::load("enUS", false).expect("card data");
        let text = String::from_utf8_lossy(&std::fs::read(path).expect("log")).to_string();
        let mut game = Game::default();
        let report = |game: &Game| {
            let (Some(me), Some(them)) = (game.local_player, game.opponent_id()) else { return };
            let known = |p: u32| -> Vec<&str> { game.entities.values().filter(|e| e.controller() == Some(p)).filter_map(|e| e.card_id.as_deref()).collect() };
            let start = std::time::Instant::now();
            let (mine, theirs) = (counters(game, &db, me, &known(me)), counters(game, &db, them, &known(them)));
            let took = start.elapsed();
            let show = |v: &[Counter]| v.iter().map(|c| format!("{}={}", c.label, c.value)).collect::<Vec<_>>().join(", ");
            println!("{} events, {:?}: you [{}] · them [{}]", game.events.len(), took, show(&mine), show(&theirs));
        };
        for line in text.lines() {
            let Some(e) = parse_line(line) else { continue };
            let complete = game.complete;
            game.apply(e);
            if game.complete && !complete {
                report(&game);
            }
        }
    }
}
