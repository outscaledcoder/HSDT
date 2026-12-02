//! A Battlegrounds combat simulator, like HDT's Bob's Buddy: both boards as a combat
//! starts, played out many times with the game's random targets, give the chances of
//! winning, tying and losing, of either hero dying, and the damage dealt or taken.
//!
//! Simulated: the attack order (left to right, each side in turn, starting with the
//! side the game started with), Taunt, Divine Shield, Poisonous and Venomous,
//! Windfury and Mega-Windfury, Reborn, and Deathrattles that summon minions (read from
//! the card's text). Minions with other effects in combat (Avenge, Rally, "whenever"
//! and "after" triggers, other Deathrattles…) are played as their stats and keywords,
//! and listed, so the odds are a guide when there are any.

use crate::cards::CardDb;
use crate::game::{BgCombat, BgMinion};
use std::sync::LazyLock;

/// A Deathrattle's minions: how many, with what stats and keywords.
#[derive(Debug, Clone, PartialEq)]
struct Summon {
    count: usize,
    attack: i64,
    health: i64,
    taunt: bool,
    shield: bool,
}

#[derive(Debug, Clone)]
struct Fighter {
    attack: i64,
    health: i64,
    taunt: bool,
    shield: bool,
    poisonous: bool,
    venomous: bool,
    attacks: u8,
    reborn: bool,
    tier: i64,
    base_attack: i64,
    deathrattle: Vec<Summon>,
    attacked: bool,
}

/// The odds, as shares of the runs (0 to 1), and the average damage.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Outcome {
    pub win: f32,
    pub tie: f32,
    pub loss: f32,
    /// Winning and the opponent's hero dying of it; losing and yours dying.
    pub win_lethal: f32,
    pub loss_lethal: f32,
    /// Average damage dealt when winning, and taken when losing.
    pub damage_dealt: f32,
    pub damage_taken: f32,
    /// Minions whose effects in combat aren't simulated (names, once each).
    pub unsupported: Vec<String>,
    pub runs: u32,
}

static SUMMON: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"deathrattle:?\s*summon (a|an|one|two|three|four|five|six|seven|\d+) (\d+)/(\d+) ([a-z' -]+?)(?: with ([a-z ]+?))?(?:\.|,| and|$)").unwrap()
});

/// What a minion's Deathrattle summons, from its text; `None` if it does something else.
fn deathrattle_summons(text: &str) -> Option<Summon> {
    let plain = crate::secrets::plain_text(text);
    let c = SUMMON.captures(&plain)?;
    let count = match &c[1] {
        "a" | "an" | "one" => 1,
        "two" => 2,
        "three" => 3,
        "four" => 4,
        "five" => 5,
        "six" => 6,
        "seven" => 7,
        n => n.parse().ok()?,
    };
    let with = c.get(5).map_or("", |m| m.as_str());
    Some(Summon { count, attack: c[2].parse().ok()?, health: c[3].parse().ok()?, taunt: with.contains("taunt"), shield: with.contains("divine shield") })
}

/// Effects in combat this simulator doesn't play out.
fn unsimulated(card: &crate::cards::Card) -> bool {
    const TRIGGERS: [&str; 8] = ["AVENGE", "BACON_RALLY", "TRIGGER_VISUAL", "START_OF_COMBAT", "OVERKILL", "CLEAVE", "FRENZY", "SPELLBURST"];
    card.mechanics.iter().any(|m| TRIGGERS.contains(&m.as_str()))
        || card.mechanics.iter().any(|m| m == "DEATHRATTLE") && card.text.as_deref().and_then(deathrattle_summons).is_none()
}

fn fighters(db: &CardDb, board: &[BgMinion], unsupported: &mut Vec<String>) -> Vec<Fighter> {
    board
        .iter()
        .map(|m| {
            let card = db.get(&m.card_id);
            if let Some(c) = card.filter(|c| unsimulated(c)) {
                if !unsupported.contains(&c.name) {
                    unsupported.push(c.name.clone());
                }
            }
            let deathrattle = card.and_then(|c| c.text.as_deref()).and_then(deathrattle_summons).into_iter().collect();
            Fighter {
                attack: m.attack,
                health: m.health,
                taunt: m.taunt,
                shield: m.divine_shield,
                poisonous: m.poisonous,
                venomous: m.venomous && !m.poisonous,
                attacks: if m.mega_windfury { 4 } else if m.windfury { 2 } else { 1 },
                reborn: m.reborn,
                tier: card.and_then(|c| c.tech_level).map_or(1, i64::from),
                base_attack: card.and_then(|c| c.attack).unwrap_or(m.attack),
                deathrattle,
                attacked: false,
            }
        })
        .collect()
}

/// A small, fast random number generator (xorshift).
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

/// Damage to a minion: a Divine Shield takes the hit; Poisonous and Venomous kill.
fn hit(target: &mut Fighter, damage: i64, deadly: bool) -> bool {
    if damage <= 0 {
        return false;
    }
    if target.shield {
        target.shield = false;
        return false;
    }
    target.health -= damage;
    if deadly {
        target.health = target.health.min(0);
    }
    true
}

/// The dead leave, left to right: Deathrattles summon in their place, Reborn ones
/// come back with 1 Health. A board holds 7.
fn clear_dead(side: &mut Vec<Fighter>) {
    let mut i = 0;
    while i < side.len() {
        if side[i].health > 0 {
            i += 1;
            continue;
        }
        let dead = side.remove(i);
        let mut at = i;
        for s in &dead.deathrattle {
            for _ in 0..s.count {
                if side.len() >= 7 {
                    break;
                }
                let token = Fighter {
                    attack: s.attack,
                    health: s.health,
                    taunt: s.taunt,
                    shield: s.shield,
                    poisonous: false,
                    venomous: false,
                    attacks: 1,
                    reborn: false,
                    tier: 1,
                    base_attack: s.attack,
                    deathrattle: Vec::new(),
                    attacked: false,
                };
                side.insert(at, token);
                at += 1;
            }
        }
        if dead.reborn && side.len() < 7 {
            side.insert(at, Fighter { attack: dead.base_attack, health: 1, reborn: false, shield: false, attacked: false, ..dead });
            at += 1;
        }
        i = at;
    }
}

/// One combat. Returns (winner: 0 you, 1 them, None a tie), and the winner's
/// surviving minions' tiers.
fn fight(boards: &[Vec<Fighter>; 2], first: usize, rng: &mut Rng) -> (Option<usize>, i64) {
    let mut sides = boards.clone();
    let mut turn = first;
    for _ in 0..400 {
        if sides[0].is_empty() || sides[1].is_empty() {
            break;
        }
        let (a, d) = (turn, 1 - turn);
        let can_attack = |s: &Vec<Fighter>| s.iter().any(|f| f.attack > 0);
        if !can_attack(&sides[a]) {
            if !can_attack(&sides[d]) {
                break;
            }
            turn = d;
            continue;
        }
        // The leftmost that hasn't attacked yet this round; a new round once all have.
        if !sides[a].iter().any(|f| !f.attacked && f.attack > 0) {
            for f in &mut sides[a] {
                f.attacked = false;
            }
        }
        let Some(i) = sides[a].iter().position(|f| !f.attacked && f.attack > 0) else { break };
        sides[a][i].attacked = true;
        let swings = sides[a][i].attacks;
        let mut me = i;
        for _ in 0..swings {
            if sides[d].is_empty() || me >= sides[a].len() || sides[a][me].health <= 0 {
                break;
            }
            let taunts: Vec<usize> = (0..sides[d].len()).filter(|&j| sides[d][j].taunt).collect();
            let j = if taunts.is_empty() { rng.below(sides[d].len()) } else { taunts[rng.below(taunts.len())] };
            let (atk_attack, atk_deadly) = (sides[a][me].attack, sides[a][me].poisonous || sides[a][me].venomous);
            let (def_attack, def_deadly) = (sides[d][j].attack, sides[d][j].poisonous || sides[d][j].venomous);
            if hit(&mut sides[d][j], atk_attack, atk_deadly) && sides[a][me].venomous {
                sides[a][me].venomous = false;
            }
            if hit(&mut sides[a][me], def_attack, def_deadly) && sides[d][j].venomous {
                sides[d][j].venomous = false;
            }
            // Where the attacker is after the dead leave (it may have died).
            let alive = sides[a][me].health > 0;
            let before = sides[a][..me].iter().filter(|f| f.health <= 0).count();
            let (left, right) = sides.split_at_mut(1);
            clear_dead(&mut left[0]);
            clear_dead(&mut right[0]);
            if !alive {
                break;
            }
            me -= before;
        }
        turn = d;
    }
    match (sides[0].is_empty(), sides[1].is_empty()) {
        (false, true) => (Some(0), sides[0].iter().map(|f| f.tier).sum()),
        (true, false) => (Some(1), sides[1].iter().map(|f| f.tier).sum()),
        _ => (None, 0),
    }
}

/// Plays the combat out `runs` times.
pub fn simulate(db: &CardDb, combat: &BgCombat, runs: u32, seed: u64) -> Outcome {
    let mut unsupported = Vec::new();
    let boards = [fighters(db, &combat.mine, &mut unsupported), fighters(db, &combat.theirs, &mut unsupported)];
    let first = if combat.i_attack_first { 0 } else { 1 };
    let mut rng = Rng(seed | 1);
    let mut out = Outcome { unsupported, runs, ..Outcome::default() };
    let (mut wins, mut ties, mut losses, mut win_lethal, mut loss_lethal) = (0u32, 0u32, 0u32, 0u32, 0u32);
    let (mut dealt, mut taken) = (0i64, 0i64);
    for _ in 0..runs.max(1) {
        match fight(&boards, first, &mut rng) {
            (Some(0), tiers) => {
                wins += 1;
                let damage = combat.my_tier + tiers;
                dealt += damage;
                if damage >= combat.their_health {
                    win_lethal += 1;
                }
            }
            (Some(_), tiers) => {
                losses += 1;
                let damage = combat.their_tier + tiers;
                taken += damage;
                if damage >= combat.my_health {
                    loss_lethal += 1;
                }
            }
            (None, _) => ties += 1,
        }
    }
    let n = runs.max(1) as f32;
    out.win = wins as f32 / n;
    out.tie = ties as f32 / n;
    out.loss = losses as f32 / n;
    out.win_lethal = win_lethal as f32 / n;
    out.loss_lethal = loss_lethal as f32 / n;
    out.damage_dealt = if wins > 0 { dealt as f32 / wins as f32 } else { 0.0 };
    out.damage_taken = if losses > 0 { taken as f32 / losses as f32 } else { 0.0 };
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minion(attack: i64, health: i64) -> BgMinion {
        BgMinion { card_id: "X".into(), attack, health, ..BgMinion::default() }
    }

    fn combat(mine: Vec<BgMinion>, theirs: Vec<BgMinion>, first: bool) -> BgCombat {
        BgCombat { turn: 2, mine, theirs, my_tier: 2, their_tier: 3, i_attack_first: first, my_health: 30, their_health: 30 }
    }

    #[test]
    fn plain_fights_go_as_they_must() {
        let db = CardDb::default();
        // A 5/5 against a 1/1: always a win; damage is your tier plus the minion's (1).
        let o = simulate(&db, &combat(vec![minion(5, 5)], vec![minion(1, 1)], false), 200, 7);
        assert_eq!((o.win, o.loss), (1.0, 0.0));
        assert!((o.damage_dealt - 3.0).abs() < 1e-6);
        // Two 2/2s trade: a tie.
        let o = simulate(&db, &combat(vec![minion(2, 2)], vec![minion(2, 2)], true), 200, 7);
        assert_eq!(o.tie, 1.0);
        // A Divine Shield wins the trade.
        let shield = BgMinion { divine_shield: true, ..minion(2, 2) };
        let o = simulate(&db, &combat(vec![shield], vec![minion(2, 2)], true), 200, 7);
        assert_eq!(o.win, 1.0);
        // Poisonous kills whatever it hits.
        let poison = BgMinion { poisonous: true, ..minion(1, 1) };
        let o = simulate(&db, &combat(vec![poison], vec![minion(1, 30)], true), 200, 7);
        assert_eq!(o.tie, 1.0);
    }

    #[test]
    fn random_targets_give_odds() {
        let db = CardDb::default();
        // Your 3/3 attacks first: into the 1/3 (then it trades with their 3/1, a tie) or
        // into the 3/1 (both die and their 1/3 is left, a loss). Half and half.
        let o = simulate(&db, &combat(vec![minion(3, 3)], vec![minion(1, 3), minion(3, 1)], true), 4000, 11);
        assert!((o.tie - 0.5).abs() < 0.05 && (o.loss - 0.5).abs() < 0.05, "{o:?}");
        assert!(o.win + o.tie + o.loss > 0.999);
        // Taunt is hit first: always the tie.
        let taunt = BgMinion { taunt: true, ..minion(1, 3) };
        let o = simulate(&db, &combat(vec![minion(3, 3)], vec![taunt, minion(3, 1)], true), 500, 11);
        assert_eq!(o.tie, 1.0, "{o:?}");
    }

    #[test]
    fn deathrattles_and_reborn() {
        assert_eq!(
            deathrattle_summons("<b>Deathrattle:</b> Summon two 1/1 Skeletons."),
            Some(Summon { count: 2, attack: 1, health: 1, taunt: false, shield: false })
        );
        assert_eq!(
            deathrattle_summons("<b>Deathrattle:</b> Summon a 2/3 Guard with <b>Taunt</b>."),
            Some(Summon { count: 1, attack: 2, health: 3, taunt: true, shield: false })
        );
        assert!(deathrattle_summons("<b>Deathrattle:</b> Give your minions +1/+1.").is_none());
        let db = CardDb::default();
        // A 2/1 trades with a 3/2; Reborn, it comes back and wins.
        let o = simulate(&db, &combat(vec![minion(2, 1)], vec![minion(3, 2)], true), 200, 3);
        assert_eq!(o.tie, 1.0, "{o:?}");
        let reborn = BgMinion { reborn: true, ..minion(2, 1) };
        let o = simulate(&db, &combat(vec![reborn], vec![minion(3, 2)], true), 200, 3);
        assert_eq!(o.win, 1.0, "{o:?}");
    }
}

/// Replays a real log (`HS_POWER_LOG`) and prints, for each combat, the simulated odds
/// and what happened (whose hero took damage after it). Run by hand:
/// `HS_POWER_LOG=...\Power.log cargo test replay_a_log -- --ignored --nocapture`.
#[cfg(test)]
mod replay {
    use super::*;
    use crate::game::Game;

    #[test]
    #[ignore]
    fn replay_a_log() {
        let Ok(path) = std::env::var("HS_POWER_LOG") else { return };
        let db = CardDb::load("enUS", false).expect("card data");
        let text = String::from_utf8_lossy(&std::fs::read(path).expect("log")).to_string();
        let mut game = Game::default();
        let mut pending: Option<(BgCombat, Outcome)> = None;
        let (mut right, mut total) = (0, 0);
        let hero_health = |g: &Game, p: u32| g.entities.values().find(|e| e.zone() == "PLAY" && e.card_type() == "HERO" && e.controller() == Some(p)).map_or(0, |h| h.int_tag("HEALTH") - h.int_tag("DAMAGE") + h.int_tag("ARMOR"));
        for line in text.lines() {
            let Some(e) = crate::power::parse_line(line) else { continue };
            let turn_before = game.turn;
            game.apply(e);
            // The turn after a combat: did your hero lose health?
            if game.turn != turn_before {
                if let (Some((c, o)), Some(me)) = (pending.take(), game.local_player) {
                    let lost = hero_health(&game, me) < c.my_health;
                    let best = if o.win >= o.loss && o.win >= o.tie { "win" } else if o.loss >= o.tie { "loss" } else { "tie" };
                    let happened = if lost { "loss" } else { "win/tie" };
                    total += 1;
                    if (lost && best == "loss") || (!lost && best != "loss") {
                        right += 1;
                    }
                    println!(
                        "turn {:>2} {}v{}: win {:>3.0}% tie {:>3.0}% loss {:>3.0}%  -> {happened}{}",
                        c.turn,
                        c.mine.len(),
                        c.theirs.len(),
                        o.win * 100.0,
                        o.tie * 100.0,
                        o.loss * 100.0,
                        if o.unsupported.is_empty() { String::new() } else { format!("  (not simulated: {})", o.unsupported.len()) }
                    );
                }
            }
            if let Some(c) = game.bg_combat.clone().filter(|c| pending.as_ref().is_none_or(|(p, _)| p.turn != c.turn) && c.turn == game.turn) {
                if pending.is_none() {
                    let o = simulate(&db, &c, 2000, 5);
                    pending = Some((c, o));
                }
            }
        }
        println!("most likely outcome right in {right} of {total} combats");
    }
}
