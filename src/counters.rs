//! Counters: running totals that some cards care about ("for each spell you've cast
//! this game"), shown for a player only when one of their cards mentions it.

use crate::cards::CardDb;
use crate::game::{Entity, Event, Game};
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
    // Battlegrounds has counters of its own instead (HDT shows only those there).
    if game.is_battlegrounds() {
        return if game.local_player == Some(player) { bg_counters(game, db, player) } else { Vec::new() };
    }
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

/// Battlegrounds counters, the ones HDT shows there: buffs and sizes the game keeps
/// for you, mostly on hidden "[DNT]" enchantments on your player (two numbers each,
/// attack and health) or as values on your player. Each shows once it matters: a value
/// above the usual, and for some a card on your board that uses it. Each has the card
/// it's about as its icon, and the cards that use it to show on hover.
fn bg_counters(game: &Game, db: &CardDb, player: u32) -> Vec<Counter> {
    let mut out = Vec::new();
    let mut add = |label: &'static str, value: String, icon: &str, related: &[&str]| {
        out.push(Counter { label, value, icon: Some(icon.to_string()), related: related.iter().map(|s| s.to_string()).collect() });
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
