//! Counters: running totals that some cards care about ("for each spell you've cast
//! this game"), shown for a player only when one of their cards mentions it.

use crate::cards::CardDb;
use crate::game::{Event, Game};
use crate::secrets::plain_text;
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq)]
pub struct Counter {
    pub label: &'static str,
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
}

const DEFS: &[Def] = &[
    Def { label: "Corpses", source: Source::Tag("CORPSES"), keywords: &["corpse"], class: Some("DEATHKNIGHT") },
    Def {
        label: "Spells cast",
        source: Source::Tag("NUM_SPELLS_PLAYED_THIS_GAME"),
        keywords: &["spells you've cast this game", "spell you've cast this game", "spells cast this game"],
        class: None,
    },
    Def {
        label: "Minions died",
        source: Source::Tag("NUM_FRIENDLY_MINIONS_THAT_DIED_THIS_GAME"),
        keywords: &["minions that died this game", "minions died this game"],
        class: None,
    },
    Def {
        label: "Armor gained",
        source: Source::Tag("ARMOR_GAINED_THIS_GAME"),
        keywords: &["armor this game", "armor you've gained"],
        class: None,
    },
    Def {
        label: "Healed",
        source: Source::Tag("AMOUNT_HEALED_THIS_GAME"),
        keywords: &["healed this game", "restored this game", "health this game"],
        class: None,
    },
    Def {
        label: "Hero Power used",
        source: Source::Tag("NUM_TIMES_HERO_POWER_USED_THIS_GAME"),
        keywords: &["hero power this game", "used your hero power"],
        class: None,
    },
    Def { label: "Herald", source: Source::Tag("HERALD_COLOSSAL_AMOUNT"), keywords: &["herald"], class: None },
    Def {
        label: "Mana spent",
        source: Source::Tag("NUM_RESOURCES_SPENT_THIS_GAME"),
        keywords: &["mana this game", "you've spent this game"],
        class: None,
    },
    Def { label: "Spell schools", source: Source::SpellSchools, keywords: &["spell school"], class: None },
    Def { label: "Jade Golem", source: Source::JadeGolem, keywords: &["jade golem"], class: None },
    Def { label: "Excavate Tier", source: Source::Excavate, keywords: &["excavate"], class: None },
];

/// Counters worth showing for `player`. `cards` are the card IDs that player is known
/// to have (deck list, cards seen), which decide what's relevant.
pub fn counters(game: &Game, db: &CardDb, player: u32, cards: &[&str]) -> Vec<Counter> {
    let class = game.hero_card(player).and_then(|h| db.get(h)?.card_class.clone()).unwrap_or_default();
    // (card, its text), in a fixed order so the icon doesn't flicker between cards.
    let mut ids: Vec<&str> = cards.iter().copied().collect::<HashSet<_>>().into_iter().collect();
    ids.sort_unstable();
    let texts: Vec<(&str, String)> =
        ids.into_iter().filter_map(|id| Some((id, plain_text(db.get(id)?.text.as_deref()?)))).collect();
    DEFS.iter()
        .filter_map(|d| {
            let about = texts.iter().find(|(_, t)| d.keywords.iter().any(|k| t.contains(k))).map(|(id, _)| id.to_string());
            if about.is_none() && d.class.is_none_or(|c| c != class) {
                return None;
            }
            let (value, related) = value_of(d, game, db, player, &class);
            Some(Counter { label: d.label, value, icon: about, related })
        })
        .collect()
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
            return (name.to_string(), treasures);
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
}
