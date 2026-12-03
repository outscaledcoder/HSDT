//! A Battlegrounds combat simulator, like HDT's Bob's Buddy: both boards as a combat
//! starts, played out many times with the game's random targets, give the chances of
//! winning, tying and losing, of either hero dying, and the damage dealt or taken.
//!
//! The boards are taken at the first attack, so Start of Combat effects have happened.
//! Simulated: the attack order (left to right, each side in turn, starting with the
//! side the game started with), Taunt, Divine Shield, Poisonous and Venomous,
//! Windfury and Mega-Windfury, Reborn, Deathrattles that summon minions (read from
//! the card's text), the Deities waking as their Aberrations die (C'Thun, N'Zoth,
//! Y'Shaarj), the Eternal Knights with their Summoner and Tycoon, Plaguerunner, the
//! "+N Attack this game" of the Undead summoned, and Wildfire Elemental. Minions with
//! other effects in combat (Avenge, Rally, "whenever" and "after" triggers, other
//! Deathrattles…) are played as their stats and keywords, and listed, so the odds are
//! a guide when there are any. Effects only in the shop aren't listed.

use crate::cards::{Card, CardDb};
use crate::game::{BgCombat, BgMinion, BgSide};
use std::sync::LazyLock;

/// A Deathrattle's minions: how many, with what stats and keywords.
#[derive(Debug, Clone, PartialEq)]
struct Summon {
    count: usize,
    attack: i64,
    health: i64,
    taunt: bool,
    shield: bool,
    /// The minion's name as the text has it (perhaps plural), and whether it's Undead.
    name: String,
    undead: bool,
}

/// Minions whose effects are played out by card.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Special {
    None,
    /// +4/+2 for each friendly Eternal Knight that died this game (twice that golden).
    Knight { golden: bool },
    /// Deathrattle: an Eternal Knight (a golden one if this is).
    Summoner { golden: bool },
    /// Avenge (5): an Eternal Knight that attacks at once.
    Tycoon { golden: bool },
    /// Deathrattle: your Undead have +2 (golden +4) Attack this game.
    Plaguerunner { bonus: i64 },
    /// After it kills the minion it attacks, the excess damage to an adjacent enemy
    /// (to both, golden).
    Wildfire { golden: bool },
    /// Woken: its stats, split amongst your other minions.
    CThun,
    /// Taunt. Deathrattle: back to sleep, until three more Aberrations die.
    NZoth,
    /// Deathrattle: your first two Aberrations that died this combat, at their max stats.
    YShaarj,
}

/// Minions played out by card, by their normal (not golden) ID.
fn special(normal_id: &str, golden: bool) -> Special {
    match normal_id {
        "BG25_008" => Special::Knight { golden },
        "BG25_009" => Special::Summoner { golden },
        "BG34_403" => Special::Tycoon { golden },
        "BG34_690" => Special::Plaguerunner { bonus: if golden { 4 } else { 2 } },
        "BGS_126" => Special::Wildfire { golden },
        "BGFYM_000" => Special::CThun,
        "BGFYM_009" => Special::NZoth,
        "BGFYM_011" => Special::YShaarj,
        _ => Special::None,
    }
}

#[derive(Debug, Clone)]
struct Fighter {
    attack: i64,
    health: i64,
    max_health: i64,
    taunt: bool,
    shield: bool,
    poisonous: bool,
    venomous: bool,
    attacks: u8,
    reborn: bool,
    tier: i64,
    base_attack: i64,
    deathrattle: Vec<Summon>,
    undead: bool,
    aberration: bool,
    special: Special,
    /// Avenge: friendly minions left to die before it triggers.
    avenge: u8,
    attacked: bool,
    /// Attacks before the next in turn (an Eternal Tycoon's Knight).
    attack_now: bool,
    /// An attacker followed while the dead leave: the depth of its attack (attacks
    /// made at once happen inside others).
    marked: u8,
}

impl Fighter {
    fn plain(attack: i64, health: i64) -> Fighter {
        Fighter {
            attack,
            health,
            max_health: health,
            taunt: false,
            shield: false,
            poisonous: false,
            venomous: false,
            attacks: 1,
            reborn: false,
            tier: 1,
            base_attack: attack,
            deathrattle: Vec::new(),
            undead: false,
            aberration: false,
            special: Special::None,
            avenge: 0,
            attacked: false,
            attack_now: false,
            marked: 0,
        }
    }

    fn gain(&mut self, attack: i64, health: i64) {
        self.attack += attack;
        self.health += health;
        self.max_health += health;
    }
}

/// One side of a combat: its minions, and what it keeps for the game or the combat.
#[derive(Debug, Clone)]
struct Side {
    board: Vec<Fighter>,
    undead_attack: i64,
    knights_dead: i64,
    /// The sleeping Deity, and how many more Aberrations must die to wake it.
    deity: Option<(Fighter, i64)>,
    /// N'Zoth as it woke, to sleep and wake again.
    nzoth: Option<Fighter>,
    /// The first two Aberrations that died, for Y'Shaarj.
    first_aberrations: Vec<Fighter>,
}

impl Side {
    /// A new Eternal Knight, with what the Knights dead so far give it.
    fn knight(&self, golden: bool) -> Fighter {
        let per = if golden { 2 } else { 1 };
        let stacks = self.knights_dead + 1;
        let mut k = Fighter::plain(4 * per * stacks + self.undead_attack, 2 * per * stacks);
        k.undead = true;
        k.tier = 2;
        k.special = Special::Knight { golden };
        k
    }

    fn token(&self, s: &Summon) -> Fighter {
        let mut f = Fighter::plain(s.attack + if s.undead { self.undead_attack } else { 0 }, s.health);
        f.base_attack = s.attack;
        f.taunt = s.taunt;
        f.shield = s.shield;
        f.undead = s.undead;
        f
    }

    /// Puts a minion in at `at`, if the board (seven at most) has room.
    fn summon(&mut self, at: usize, f: Fighter) -> bool {
        if self.board.len() >= 7 {
            return false;
        }
        self.board.insert(at.min(self.board.len()), f);
        true
    }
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
    Some(Summon {
        count,
        attack: c[2].parse().ok()?,
        health: c[3].parse().ok()?,
        taunt: with.contains("taunt"),
        shield: with.contains("divine shield"),
        name: c[4].trim().to_string(),
        undead: false,
    })
}

/// Words of effects that happen in the shop, or have happened by the first attack.
const NOT_IN_COMBAT: [&str; 26] = [
    "tavern", "gold", "refresh", "your hand", "discover", "you sell", "you buy", "buy ", "you play", "you cast", "spend", "start of your turn",
    "end of your turn", "discard", "magnetize", "added to your hand", "start of combat", "keep bonus keywords", "keeps bonus keywords", "mission:",
    "deity", "get a ", "get an ", "get two ", "get 2 ", "get the ",
];

/// Whether a card has effects in combat this simulator doesn't play out.
fn unsimulated(db: &CardDb, card: &Card) -> bool {
    if special(db.bg_normal_id(&card.id), false) != Special::None {
        return false;
    }
    const TRIGGERS: [&str; 7] = ["AVENGE", "BACON_RALLY", "TRIGGER_VISUAL", "OVERKILL", "CLEAVE", "FRENZY", "SPELLBURST"];
    let raw = card.text.as_deref().unwrap_or("");
    let triggers = card.mechanics.iter().any(|m| TRIGGERS.contains(&m.as_str()));
    let deathrattle = card.mechanics.iter().any(|m| m == "DEATHRATTLE") && deathrattle_summons(raw).is_none();
    if !triggers && !deathrattle {
        return false;
    }
    // "Keeps the stats gained in combat" is about the shop.
    let text = crate::secrets::plain_text(raw).replace("gained in combat", "").replace("outside combat", "");
    let in_combat = ["in combat", "each combat", "this combat"].iter().any(|w| text.contains(w));
    in_combat || !NOT_IN_COMBAT.iter().any(|w| text.contains(w))
}

fn fighter(db: &CardDb, m: &BgMinion, unsupported: &mut Vec<String>) -> Fighter {
    let card = db.get(&m.card_id);
    if let Some(c) = card.filter(|c| unsimulated(db, c)) {
        if !unsupported.contains(&c.name) {
            unsupported.push(c.name.clone());
        }
    }
    let tribe = |c: &Card, t: &str| c.races.iter().any(|r| r == t || r == "ALL");
    let deathrattle = card
        .and_then(|c| c.text.as_deref())
        .and_then(deathrattle_summons)
        .map(|mut s| {
            // The minion summoned, by its name (singular or plural), for its tribe.
            let name = s.name.strip_suffix('s').filter(|_| db.minion_named(&s.name).is_none()).unwrap_or(&s.name);
            s.undead = db.minion_named(name).is_some_and(|c| tribe(c, "UNDEAD"));
            s
        })
        .into_iter()
        .collect();
    let special = special(db.bg_normal_id(&m.card_id), m.golden);
    let deity = matches!(special, Special::CThun | Special::NZoth | Special::YShaarj);
    Fighter {
        attack: m.attack,
        health: m.health,
        max_health: m.health,
        taunt: m.taunt,
        shield: m.divine_shield,
        poisonous: m.poisonous,
        venomous: m.venomous && !m.poisonous,
        attacks: if m.mega_windfury { 4 } else if m.windfury { 2 } else { 1 },
        reborn: m.reborn,
        tier: card.and_then(|c| c.tech_level).map_or(1, i64::from),
        base_attack: card.and_then(|c| c.attack).unwrap_or(m.attack),
        deathrattle,
        undead: card.is_some_and(|c| tribe(c, "UNDEAD")),
        aberration: !deity && card.is_some_and(|c| tribe(c, "ABERRATION")),
        special,
        avenge: if matches!(special, Special::Tycoon { .. }) { 5 } else { 0 },
        attacked: false,
        attack_now: false,
        marked: 0,
    }
}

fn side(db: &CardDb, board: &[BgMinion], extra: &BgSide, unsupported: &mut Vec<String>) -> Side {
    let deity = extra.deity.as_ref().and_then(|d| {
        let card = db.by_dbf(d.dbf_id)?;
        let golden = card.id.ends_with("_G");
        let mut f = Fighter::plain(d.attack, d.health);
        f.special = special(db.bg_normal_id(&card.id), golden);
        f.taunt = card.mechanics.iter().any(|m| m == "TAUNT");
        Some((f, d.left))
    });
    let board_fighters: Vec<Fighter> = board.iter().map(|m| fighter(db, m, unsupported)).collect();
    Side {
        undead_attack: extra.undead_attack,
        knights_dead: extra.knights_dead,
        nzoth: deity.as_ref().map(|(f, _)| f).into_iter().chain(&board_fighters).find(|f| f.special == Special::NZoth).cloned(),
        board: board_fighters,
        deity,
        first_aberrations: Vec::new(),
    }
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

/// A Deity wakes at `at`; C'Thun shares its stats out amongst the others.
fn wake(side: &mut Side, at: usize, deity: Fighter) -> usize {
    let (attack, health, cthun) = (deity.attack, deity.health, deity.special == Special::CThun);
    if !side.summon(at, deity) {
        return at;
    }
    if cthun {
        let others: Vec<usize> = (0..side.board.len()).filter(|&i| i != at && side.board[i].health > 0).collect();
        let n = others.len() as i64;
        for (k, &i) in others.iter().enumerate() {
            let k = k as i64;
            let share = |total: i64| total / n.max(1) + i64::from(k < total % n.max(1));
            side.board[i].gain(share(attack), share(health));
        }
    }
    at + 1
}

/// The dead leave, left to right: their Deathrattles summon in their place, Reborn ones
/// come back with 1 Health, the Knights left grow, Aberrations wake the Deity, and
/// Avenge counts down. Whether any died.
fn clear_dead(side: &mut Side) -> bool {
    let mut any = false;
    let mut i = 0;
    while i < side.board.len() {
        if side.board[i].health > 0 {
            i += 1;
            continue;
        }
        any = true;
        let dead = side.board.remove(i);
        let mut at = i;
        match dead.special {
            Special::Knight { .. } => {
                side.knights_dead += 1;
                for f in side.board.iter_mut().filter(|f| f.health > 0) {
                    if let Special::Knight { golden } = f.special {
                        let per = if golden { 2 } else { 1 };
                        f.gain(4 * per, 2 * per);
                    }
                }
            }
            Special::Plaguerunner { bonus } => {
                side.undead_attack += bonus;
                for f in side.board.iter_mut().filter(|f| f.undead) {
                    f.attack += bonus;
                }
            }
            _ => {}
        }
        for s in &dead.deathrattle {
            for _ in 0..s.count {
                let token = side.token(s);
                if side.summon(at, token) {
                    at += 1;
                }
            }
        }
        match dead.special {
            Special::Summoner { golden } => {
                let k = side.knight(golden);
                if side.summon(at, k) {
                    at += 1;
                }
            }
            Special::NZoth => {
                if let Some(n) = side.nzoth.clone() {
                    side.deity = Some((n, 3));
                }
            }
            Special::YShaarj => {
                for f in side.first_aberrations.clone() {
                    if side.summon(at, f) {
                        at += 1;
                    }
                }
            }
            _ => {}
        }
        if dead.reborn {
            let back = match dead.special {
                Special::Knight { golden } => {
                    let health = 1 + 2 * if golden { 2 } else { 1 } * side.knights_dead;
                    Fighter { health, max_health: health, ..side.knight(golden) }
                }
                _ => Fighter {
                    attack: dead.base_attack + if dead.undead { side.undead_attack } else { 0 },
                    health: 1,
                    max_health: 1,
                    reborn: false,
                    shield: false,
                    attacked: false,
                    attack_now: false,
                    marked: 0,
                    ..dead.clone()
                },
            };
            if side.summon(at, back) {
                at += 1;
            }
        }
        if dead.aberration {
            if side.first_aberrations.len() < 2 {
                side.first_aberrations.push(Fighter { health: dead.max_health, attacked: false, attack_now: false, marked: 0, ..dead.clone() });
            }
            if let Some((_, left)) = side.deity.as_mut() {
                *left -= 1;
                if *left <= 0 {
                    let (deity, _) = side.deity.take().unwrap();
                    at = wake(side, at, deity);
                }
            }
        }
        // Avenge: a friendly minion died.
        let mut j = 0;
        while j < side.board.len() {
            let f = &mut side.board[j];
            if f.avenge > 0 && f.health > 0 {
                f.avenge -= 1;
                if f.avenge == 0 {
                    f.avenge = 5;
                    if let Special::Tycoon { golden } = f.special {
                        let mut k = side.knight(golden);
                        k.attack_now = true;
                        if side.summon(j + 1, k) {
                            if j < at {
                                at += 1;
                            }
                            j += 1;
                        }
                    }
                }
            }
            j += 1;
        }
        i = at;
    }
    any
}

/// The dead leave both sides, and minions that attack at once do, until all is still.
fn settle(sides: &mut [Side; 2], rng: &mut Rng, depth: u8) {
    loop {
        let (left, right) = sides.split_at_mut(1);
        let died = clear_dead(&mut left[0]) | clear_dead(&mut right[0]);
        let now = (0..2).find_map(|s| sides[s].board.iter().position(|f| f.attack_now).map(|i| (s, i)));
        if let Some((s, i)) = now {
            sides[s].board[i].attack_now = false;
            strike(sides, s, i, rng, depth + 1);
        } else if !died {
            break;
        }
    }
}

/// One attack by side `a`'s minion at `me` on a random enemy (Taunts first). Where
/// the attacker is afterwards, if it lives.
fn strike(sides: &mut [Side; 2], a: usize, me: usize, rng: &mut Rng, depth: u8) -> Option<usize> {
    let d = 1 - a;
    if sides[d].board.is_empty() {
        return Some(me);
    }
    let taunts: Vec<usize> = (0..sides[d].board.len()).filter(|&j| sides[d].board[j].taunt).collect();
    let j = if taunts.is_empty() { rng.below(sides[d].board.len()) } else { taunts[rng.below(taunts.len())] };
    let attacker = &sides[a].board[me];
    let (atk_attack, atk_deadly, special) = (attacker.attack, attacker.poisonous || attacker.venomous, attacker.special);
    let target = &sides[d].board[j];
    let (def_attack, def_deadly, def_health, def_shield) = (target.attack, target.poisonous || target.venomous, target.health, target.shield);
    if hit(&mut sides[d].board[j], atk_attack, atk_deadly) && sides[a].board[me].venomous {
        sides[a].board[me].venomous = false;
    }
    if hit(&mut sides[a].board[me], def_attack, def_deadly) && sides[d].board[j].venomous {
        sides[d].board[j].venomous = false;
    }
    if let Special::Wildfire { golden } = special {
        let excess = atk_attack - def_health;
        if !def_shield && sides[d].board[j].health <= 0 && excess > 0 {
            let n = sides[d].board.len();
            let mut next: Vec<usize> = [j.checked_sub(1), (j + 1 < n).then_some(j + 1)].into_iter().flatten().collect();
            if !golden && next.len() > 1 {
                next = vec![next[rng.below(2)]];
            }
            for k in next {
                hit(&mut sides[d].board[k], excess, false);
            }
        }
    }
    let alive = sides[a].board[me].health > 0;
    sides[a].board[me].marked = depth;
    settle(sides, rng, depth);
    let at = sides[a].board.iter().position(|f| f.marked == depth);
    if let Some(p) = at {
        sides[a].board[p].marked = 0;
    }
    at.filter(|_| alive)
}

/// One combat. Returns (winner: 0 you, 1 them, None a tie), and the winner's
/// surviving minions' tiers.
fn fight(start: &[Side; 2], first: usize, rng: &mut Rng) -> (Option<usize>, i64) {
    let mut sides = start.clone();
    let mut turn = first;
    for _ in 0..400 {
        if sides[0].board.is_empty() || sides[1].board.is_empty() {
            break;
        }
        let (a, d) = (turn, 1 - turn);
        let can_attack = |s: &Side| s.board.iter().any(|f| f.attack > 0);
        if !can_attack(&sides[a]) {
            if !can_attack(&sides[d]) {
                break;
            }
            turn = d;
            continue;
        }
        // The leftmost that hasn't attacked yet this round; a new round once all have.
        if !sides[a].board.iter().any(|f| !f.attacked && f.attack > 0) {
            for f in &mut sides[a].board {
                f.attacked = false;
            }
        }
        let Some(i) = sides[a].board.iter().position(|f| !f.attacked && f.attack > 0) else { break };
        sides[a].board[i].attacked = true;
        let mut me = i;
        for _ in 0..sides[a].board[i].attacks {
            if sides[d].board.is_empty() {
                break;
            }
            match strike(&mut sides, a, me, rng, 1) {
                Some(at) => me = at,
                None => break,
            }
        }
        turn = d;
    }
    match (sides[0].board.is_empty(), sides[1].board.is_empty()) {
        (false, true) => (Some(0), sides[0].board.iter().map(|f| f.tier).sum()),
        (true, false) => (Some(1), sides[1].board.iter().map(|f| f.tier).sum()),
        _ => (None, 0),
    }
}

/// Plays the combat out `runs` times.
pub fn simulate(db: &CardDb, combat: &BgCombat, runs: u32, seed: u64) -> Outcome {
    let mut unsupported = Vec::new();
    let sides = [side(db, &combat.mine, &combat.my_side, &mut unsupported), side(db, &combat.theirs, &combat.their_side, &mut unsupported)];
    let first = if combat.i_attack_first { 0 } else { 1 };
    let mut rng = Rng(seed | 1);
    let mut out = Outcome { unsupported, runs, ..Outcome::default() };
    let (mut wins, mut ties, mut losses, mut win_lethal, mut loss_lethal) = (0u32, 0u32, 0u32, 0u32, 0u32);
    let (mut dealt, mut taken) = (0i64, 0i64);
    for _ in 0..runs.max(1) {
        match fight(&sides, first, &mut rng) {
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
        BgCombat { turn: 2, mine, theirs, my_tier: 2, their_tier: 3, i_attack_first: first, my_health: 30, their_health: 30, ..BgCombat::default() }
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
            Some(Summon { count: 2, attack: 1, health: 1, taunt: false, shield: false, name: "skeletons".into(), undead: false })
        );
        assert_eq!(
            deathrattle_summons("<b>Deathrattle:</b> Summon a 2/3 Guard with <b>Taunt</b>."),
            Some(Summon { count: 1, attack: 2, health: 3, taunt: true, shield: false, name: "guard".into(), undead: false })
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

    /// A little card data: the Deities, an Aberration, an Undead and its Skeletons, and
    /// cards with effects in the shop or in combat.
    fn db() -> CardDb {
        CardDb::from_json(
            br#"[
            {"id":"BGFYM_000","dbfId":130610,"name":"C'Thun","type":"MINION","attack":1,"health":1,"techLevel":1},
            {"id":"AB","dbfId":1,"name":"Abomination","type":"MINION","races":["ABERRATION"],"attack":1,"health":1,"techLevel":1},
            {"id":"BH","dbfId":2,"name":"Bonehead","type":"MINION","races":["UNDEAD"],"attack":1,"health":1,"techLevel":1,"mechanics":["DEATHRATTLE"],"text":"<b>Deathrattle:</b> Summon two 1/1 Skeletons."},
            {"id":"SK","dbfId":3,"name":"Skeleton","type":"MINION","races":["UNDEAD"],"attack":1,"health":1,"techLevel":1},
            {"id":"SHOP1","dbfId":4,"name":"Shop One","type":"MINION","mechanics":["TRIGGER_VISUAL"],"text":"Whenever you play an Elemental, give it <b>Divine Shield</b>."},
            {"id":"SHOP2","dbfId":5,"name":"Shop Two","type":"MINION","mechanics":["BACON_RALLY"],"text":"<b>Rally:</b> Get a random Beast."},
            {"id":"SHOP3","dbfId":6,"name":"Shop Three","type":"MINION","mechanics":["DEATHRATTLE"],"text":"<b>Deathrattle:</b> Get a random 1-Cost Tavern spell."},
            {"id":"SHOP4","dbfId":7,"name":"Shop Four","type":"MINION","mechanics":["TRIGGER_VISUAL"],"text":"This permanently keeps <b>Bonus Keywords</b> and stats gained in combat."},
            {"id":"FIGHT1","dbfId":8,"name":"Fight One","type":"MINION","mechanics":["TRIGGER_VISUAL"],"text":"After a different friendly <b>Deathrattle</b> minion dies in combat, gain its <b>Deathrattle</b>."},
            {"id":"FIGHT2","dbfId":9,"name":"Fight Two","type":"MINION","mechanics":["BACON_RALLY"],"text":"<b>Rally:</b> Give your other minions +4/+1."},
            {"id":"BG34_403","dbfId":10,"name":"Eternal Tycoon","type":"MINION","mechanics":["AVENGE"],"text":"<b>Avenge (5):</b> Summon an Eternal Knight. It attacks immediately."}
            ]"#,
        )
        .unwrap()
    }

    #[test]
    fn effects_only_in_the_shop_arent_listed() {
        let db = db();
        let listed = |id: &str| unsimulated(&db, db.get(id).unwrap());
        for id in ["SHOP1", "SHOP2", "SHOP3", "SHOP4", "BG34_403", "BH"] {
            assert!(!listed(id), "{id}");
        }
        for id in ["FIGHT1", "FIGHT2"] {
            assert!(listed(id), "{id}");
        }
    }

    #[test]
    fn eternal_knights_grow_as_they_die() {
        let db = CardDb::default();
        let knight = |a, h| BgMinion { card_id: "BG25_008".into(), ..minion(a, h) };
        // The first Knight dies on a 5/9; the second, 8/4 now, trades with it. Without
        // the +4/+2 the 5/9 would live.
        let o = simulate(&db, &combat(vec![knight(4, 2), knight(4, 2)], vec![minion(5, 9)], true), 200, 1);
        assert_eq!(o.tie, 1.0, "{o:?}");
        // Eternal Summoner's Knight has the two that died before: 12/6, and it wins.
        let summoner = BgMinion { card_id: "BG25_009".into(), ..minion(8, 1) };
        let mut c = combat(vec![summoner], vec![minion(1, 20)], true);
        c.my_side.knights_dead = 2;
        assert_eq!(simulate(&db, &c, 200, 1).win, 1.0);
        // With none before, it's a 4/2 and loses.
        c.my_side.knights_dead = 0;
        assert_eq!(simulate(&db, &c, 200, 1).loss, 1.0);
    }

    #[test]
    fn undead_have_their_attack_this_game() {
        let db = db();
        // The Skeletons hit for 1 + 3: the second one kills the 1/8.
        let bonehead = BgMinion { card_id: "BH".into(), ..minion(1, 1) };
        let mut c = combat(vec![bonehead], vec![minion(1, 8)], true);
        c.my_side.undead_attack = 3;
        assert_eq!(simulate(&db, &c, 200, 1).tie, 1.0);
        // Plaguerunner's Deathrattle gives the Skeleton beside it +2: it trades with the 1/3.
        let plaguerunner = BgMinion { card_id: "BG34_690".into(), ..minion(1, 1) };
        let skeleton = BgMinion { card_id: "SK".into(), ..minion(1, 1) };
        let o = simulate(&db, &combat(vec![plaguerunner, skeleton], vec![minion(1, 3)], true), 200, 1);
        assert_eq!(o.tie, 1.0, "{o:?}");
    }

    #[test]
    fn a_deity_wakes_when_its_aberrations_die() {
        let db = db();
        // Their Aberration dies to your 2/10, and C'Thun (5/5) wakes in its place.
        let aberration = BgMinion { card_id: "AB".into(), ..minion(1, 1) };
        let mut c = combat(vec![minion(2, 10)], vec![aberration], true);
        assert_eq!(simulate(&db, &c, 200, 1).win, 1.0);
        c.their_side.deity = Some(crate::game::BgDeity { dbf_id: 130610, attack: 5, health: 5, left: 1 });
        assert_eq!(simulate(&db, &c, 200, 1).loss, 1.0);
        // C'Thun's stats are shared out amongst the others when it wakes.
        let mut side = Side { board: vec![Fighter::plain(1, 1), Fighter::plain(1, 1)], undead_attack: 0, knights_dead: 0, deity: None, nzoth: None, first_aberrations: Vec::new() };
        let cthun = Fighter { special: Special::CThun, ..Fighter::plain(4, 5) };
        assert_eq!(wake(&mut side, 1, cthun), 2);
        let stats: Vec<(i64, i64)> = side.board.iter().map(|f| (f.attack, f.health)).collect();
        assert_eq!(stats, [(3, 4), (4, 5), (3, 3)]);
    }

    #[test]
    fn wildfire_elemental_burns_the_neighbours() {
        let db = CardDb::default();
        let wildfire = |golden| BgMinion { card_id: "BGS_126".into(), golden, ..minion(10, 3) };
        let taunt = BgMinion { taunt: true, ..minion(1, 2) };
        let theirs = vec![minion(3, 3), taunt, minion(3, 3)];
        // Golden: the 8 left over goes to both neighbours, and all three die at once.
        assert_eq!(simulate(&db, &combat(vec![wildfire(true)], theirs.clone(), true), 200, 1).win, 1.0);
        // Normal: to one; the other trades with it.
        assert_eq!(simulate(&db, &combat(vec![wildfire(false)], theirs, true), 200, 1).tie, 1.0);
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
            // BB_SHOW: every hero of yours in play at the turns around it.
            if game.turn != turn_before {
                if let (Ok(t), Some(me)) = (std::env::var("BB_SHOW"), game.local_player) {
                    let t: u32 = t.parse().unwrap_or(0);
                    if (t..t + 4).contains(&game.turn) {
                        let mut heroes: Vec<String> = game
                            .entities
                            .iter()
                            .filter(|(_, e)| e.zone() == "PLAY" && e.card_type() == "HERO" && e.controller() == Some(me))
                            .map(|(id, e)| format!("{id} {} hp {} dmg {} armor {}", e.card_id.as_deref().unwrap_or("?"), e.int_tag("HEALTH"), e.int_tag("DAMAGE"), e.int_tag("ARMOR")))
                            .collect();
                        heroes.sort();
                        println!("  turn {} heroes: {}", game.turn, heroes.join(" ; "));
                        let mut by: std::collections::BTreeMap<u32, Vec<String>> = Default::default();
                        for e in game.entities.values().filter(|e| e.zone() == "PLAY" && e.card_type() == "MINION") {
                            by.entry(e.controller().unwrap_or(0)).or_default().push(format!("{} {}/{}", db.name(e.card_id.as_deref().unwrap_or("")), e.int_tag("ATK"), e.int_tag("HEALTH") - e.int_tag("DAMAGE")));
                        }
                        for (c, m) in by {
                            println!("    player {c}: {}", m.join(" | "));
                        }
                    }
                }
            }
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
                        if o.unsupported.is_empty() { String::new() } else { format!("  (not simulated: {})", o.unsupported.join(", ")) }
                    );
                }
            }
            if let Some(c) = game.bg_combat.clone().filter(|c| pending.as_ref().is_none_or(|(p, _)| p.turn != c.turn) && c.turn == game.turn) {
                if pending.is_none() {
                    // BB_SHOW=<turn>: the boards as the simulator gets them.
                    if std::env::var("BB_SHOW").is_ok_and(|t| t == c.turn.to_string()) {
                        let show = |side: &[BgMinion]| {
                            side.iter()
                                .map(|m| {
                                    let mut k = String::new();
                                    for (on, tag) in [(m.taunt, "T"), (m.divine_shield, "D"), (m.reborn, "R"), (m.venomous, "V"), (m.windfury, "W"), (m.golden, "G")] {
                                        if on {
                                            k.push_str(tag);
                                        }
                                    }
                                    format!("{} {}/{}{}", db.name(&m.card_id), m.attack, m.health, if k.is_empty() { String::new() } else { format!(" [{k}]") })
                                })
                                .collect::<Vec<_>>()
                                .join(" | ")
                        };
                        println!("  mine (tier {}, {} hp): {}", c.my_tier, c.my_health, show(&c.mine));
                        println!("  theirs (tier {}, {} hp): {}", c.their_tier, c.their_health, show(&c.theirs));
                        println!("  I attack first: {}", c.i_attack_first);
                        println!("  sides: mine {:?} | theirs {:?}", c.my_side, c.their_side);
                    }
                    let o = simulate(&db, &c, 2000, 5);
                    pending = Some((c, o));
                }
            }
        }
        println!("most likely outcome right in {right} of {total} combats");
    }
}
