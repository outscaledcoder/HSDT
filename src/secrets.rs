//! Secrets helper: which secrets a face-down enemy secret can still be.
//!
//! Each secret has a trigger, read from its card text ("When your opponent plays a
//! minion", ...). When we do something that would have set a trigger off and the
//! secret stays face down, that trigger is ruled out for it.
//!
//! This is deliberately cautious: if any enemy secret goes off during an action, or
//! the action couldn't have triggered some secrets anyway (a full board), nothing is
//! ruled out for that action. A secret is greyed out only when we're sure.

use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Trigger {
    /// "When your opponent plays a minion"
    MinionPlayed,
    /// "When your opponent casts a spell"
    SpellCast,
    /// "When an enemy casts a spell on a minion"
    SpellOnMinion,
    /// "When an enemy minion attacks"
    MinionAttacks,
    /// "When a minion attacks your hero"
    MinionAttacksHero,
    /// "When your hero is attacked", "When an enemy attacks your hero"
    HeroAttacked,
    /// "When one of your minions is attacked"
    MinionAttacked,
    /// "When an enemy attacks"
    AnyAttack,
    /// "After your opponent uses their Hero Power"
    HeroPower,
    /// "When one of your minions dies"
    FriendlyMinionDies,
    /// "When your hero takes damage"
    HeroDamaged,
}

/// What sets a secret off, from its card text. `None` when the text doesn't match
/// a trigger we follow; those secrets are never ruled out.
pub fn trigger_of(card_text: &str) -> Option<Trigger> {
    let t = plain_text(card_text);
    let has = |s: &str| t.contains(s);
    use Trigger as T;
    if has("would take fatal damage") || has("would die") {
        return None;
    }
    if has("casts a spell on a minion") || has("spell on a minion") || has("targets a minion with a spell") {
        return Some(T::SpellOnMinion);
    }
    if has("plays a minion") || has("minion is played") || has("summons a minion") {
        return Some(T::MinionPlayed);
    }
    if has("casts a spell") || has("spell is cast") {
        return Some(T::SpellCast);
    }
    if has("minion attacks your hero") {
        return Some(T::MinionAttacksHero);
    }
    if has("attacks your hero") || has("your hero is attacked") {
        return Some(T::HeroAttacked);
    }
    if has("of your minions is attacked") || has("friendly minion is attacked") {
        return Some(T::MinionAttacked);
    }
    if has("enemy minion attacks") || has("when a minion attacks") {
        return Some(T::MinionAttacks);
    }
    if has("when an enemy attacks") {
        return Some(T::AnyAttack);
    }
    if has("hero power") && (has("uses their") || has("uses a")) {
        return Some(T::HeroPower);
    }
    if has("of your minions dies") || has("friendly minion dies") || has("of your minions die") {
        return Some(T::FriendlyMinionDies);
    }
    if has("your hero takes damage") {
        return Some(T::HeroDamaged);
    }
    None
}

/// Card text without markup: "<b>Secret:</b> When..." -> "secret: when...".
pub fn plain_text(text: &str) -> String {
    let text = text.replace("[x]", "");
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if in_tag => {}
            '\n' => out.push(' '),
            '$' | '#' => {}
            c => out.extend(c.to_lowercase()),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// An enemy secret we can't see, and the triggers it has been shown not to have.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HiddenSecret {
    pub entity: u32,
    /// e.g. "MAGE". Empty when the game didn't say.
    pub class: String,
    pub ruled_out: HashSet<Trigger>,
    /// Triggers that happened while the enemy board was full: they rule out the
    /// secrets that don't summon anything (the ones that do had no room to).
    pub ruled_out_unless_summons: HashSet<Trigger>,
}

impl HiddenSecret {
    /// Whether this secret can't be one with `trigger` and the given card text.
    pub fn rules_out(&self, trigger: Trigger, card_text: &str) -> bool {
        self.ruled_out.contains(&trigger) || (self.ruled_out_unless_summons.contains(&trigger) && !summons(card_text))
    }
}

/// The secret puts a minion on its owner's board, so it needs room there.
pub fn summons(card_text: &str) -> bool {
    plain_text(card_text).contains("summon")
}

/// Everything we did inside one top-level action (a BLOCK_START...BLOCK_END),
/// collected so we can judge the secrets once the action has played out.
#[derive(Debug, Clone, Default)]
pub struct Action {
    /// What the action would have triggered, had a secret been listening.
    pub triggers: Vec<Trigger>,
    /// An enemy secret went off (or was otherwise revealed) during the action.
    pub secret_revealed: bool,
    /// The enemy board was full when the action began: secrets that summon couldn't fire.
    pub enemy_board_full: bool,
    /// Secrets already in play when the action began; only they can be judged by it.
    pub secrets_at_start: Vec<u32>,
}

impl Action {
    /// Rules the action's triggers out for every secret that's still face down.
    pub fn apply(&self, secrets: &mut [HiddenSecret]) {
        if self.secret_revealed {
            return;
        }
        for s in secrets.iter_mut().filter(|s| self.secrets_at_start.contains(&s.entity)) {
            for &t in &self.triggers {
                if self.enemy_board_full {
                    s.ruled_out_unless_summons.insert(t);
                } else {
                    s.ruled_out.insert(t);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_secret_texts() {
        let cases = [
            ("<b>Secret:</b> When your opponent plays a minion, summon a copy of it.", Some(Trigger::MinionPlayed)),
            ("<b>Secret:</b> When your opponent casts a spell, <b>Counter</b> it.", Some(Trigger::SpellCast)),
            ("<b>Secret:</b> When an enemy minion attacks, return it to its owner's hand. It costs (2) more.", Some(Trigger::MinionAttacks)),
            ("<b>Secret:</b> When your hero is attacked, deal $2 damage to all enemies.", Some(Trigger::HeroAttacked)),
            ("<b>Secret:</b> When a minion attacks your hero, destroy it.", Some(Trigger::MinionAttacksHero)),
            ("<b>Secret:</b> When one of your minions is attacked, summon three 1/1 Snakes.", Some(Trigger::MinionAttacked)),
            ("<b>Secret:</b> When an enemy attacks, summon a 2/1 Defender as the new target.", Some(Trigger::AnyAttack)),
            ("<b>Secret:</b> After your opponent uses their Hero Power, deal $5 damage to a random enemy.", Some(Trigger::HeroPower)),
            ("<b>Secret:</b> When a friendly minion dies, return it to life with 1 Health.", Some(Trigger::FriendlyMinionDies)),
            ("<b>Secret:</b> When your hero takes damage, deal that much damage to the enemy hero.", Some(Trigger::HeroDamaged)),
            ("<b>Secret:</b> When your hero takes fatal damage, prevent it and become <b>Immune</b> this turn.", None),
            ("<b>Secret:</b> When an enemy casts a spell on a minion, summon a 1/3 as the new target.", Some(Trigger::SpellOnMinion)),
        ];
        for (text, want) in cases {
            assert_eq!(trigger_of(text), want, "{text}");
        }
    }

    #[test]
    fn a_revealed_secret_protects_the_others() {
        let mut secrets = vec![HiddenSecret { entity: 1, ..Default::default() }];
        let action = Action {
            triggers: vec![Trigger::SpellCast],
            secret_revealed: true,
            secrets_at_start: vec![1],
            ..Default::default()
        };
        action.apply(&mut secrets);
        assert!(secrets[0].ruled_out.is_empty());
        let action = Action { triggers: vec![Trigger::SpellCast], secrets_at_start: vec![1], ..Default::default() };
        action.apply(&mut secrets);
        assert!(secrets[0].ruled_out.contains(&Trigger::SpellCast));
        // A secret played during the action isn't judged by it.
        secrets.push(HiddenSecret { entity: 2, ..Default::default() });
        let action = Action { triggers: vec![Trigger::MinionPlayed], secrets_at_start: vec![1], ..Default::default() };
        action.apply(&mut secrets);
        assert!(secrets[1].ruled_out.is_empty());
    }

    /// Attacking into a full board: Snake Trap had no room to summon its snakes, so
    /// it's still possible; a secret that doesn't summon would have gone off.
    #[test]
    fn a_full_board_only_spares_secrets_that_summon() {
        let mut secrets = vec![HiddenSecret { entity: 1, ..Default::default() }];
        let action = Action { triggers: vec![Trigger::MinionAttacked], secrets_at_start: vec![1], enemy_board_full: true, ..Default::default() };
        action.apply(&mut secrets);
        let snake_trap = "<b>Secret:</b> When one of your minions is attacked, summon three 1/1 Snakes.";
        let freezing = "<b>Secret:</b> When one of your minions is attacked, <b>Freeze</b> the attacker.";
        assert!(!secrets[0].rules_out(Trigger::MinionAttacked, snake_trap));
        assert!(secrets[0].rules_out(Trigger::MinionAttacked, freezing));
    }
}
