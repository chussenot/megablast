//! Graze, kill chain, score and Megablast charge (§4, §5, §11).

use super::megablast::{multiplier_for, next_milestone, CHAIN_WINDOW};
use super::{player, GameState, Hint, PlayPhase};
use super::{Bullet, Game};
use crate::events::{ChainBreakCause, GameEvent};

/// Graze reach beyond the bullet radius (§5).
pub const GRAZE_RADIUS: f32 = 20.0;
/// `Hint::Graze` when a bullet first comes this close.
pub const GRAZE_HINT_RADIUS: f32 = 30.0;
pub const GRAZE_CHARGE: f32 = 15.0;
pub const GRAZE_SCORE: u32 = 20;
/// Overflow charge (stocks at capacity) becomes this much score per unit.
pub const OVERFLOW_SCORE: f32 = 5.0;
/// Charge per point of shot damage to a boss or mid-boss (§4).
pub const BOSS_DAMAGE_CHARGE: f32 = 0.1;

/// Per-sector counters for the tally and rank (§11).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SectorStats {
    pub grazes: u32,
    pub kills: u32,
    pub spawned: u32,
    pub hull_hits: u32,
    pub deaths: u32,
    pub cancels: u32,
    pub credits_earned: u32,
    /// The boss fight's length; `None` until defeated (or after a timeout).
    pub boss_time_s: Option<f32>,
}

impl Game {
    /// Adds `base × multiplier` to the score; returns what was added.
    pub(crate) fn add_score_mult(&mut self, base: u32) -> u32 {
        let s = base * self.chain.multiplier as u32;
        self.score = self.score.saturating_add(s);
        s
    }

    /// Unmultiplied score (boss defeats, tally, extends, overflow).
    pub(crate) fn add_score(&mut self, s: u32) {
        self.score = self.score.saturating_add(s);
    }

    /// Refreshes the chain window to full.
    pub(crate) fn chain_refresh(&mut self) {
        self.chain.timer = CHAIN_WINDOW;
    }

    /// Adds `n` to the chain (kills 1, parts 5, phases 10), refreshing it.
    pub(crate) fn chain_add(&mut self, n: u32) {
        let old = self.chain.count;
        let c = &mut self.chain;
        c.count += n;
        c.timer = CHAIN_WINDOW;
        c.multiplier = multiplier_for(c.count);
        c.best = c.best.max(c.count);
        let mut m = next_milestone(old);
        while m <= self.chain.count {
            self.events.push(GameEvent::ChainMilestone {
                count: m,
                multiplier: multiplier_for(m),
            });
            m = next_milestone(m);
        }
    }

    /// The chain is frozen in gates, WARNING/entrance, boss transitions
    /// and BossDefeated (§5); hitstop and pause never reach this.
    pub(crate) fn chain_frozen(&self) -> bool {
        use PlayPhase::*;
        let phase_frozen = matches!(
            self.state,
            GameState::SectorIntro
                | GameState::Playing(
                    MidBossGate | MidBossWarning | BossGate | BossWarning | BossDefeated
                )
        );
        phase_frozen || self.boss.as_ref().is_some_and(|b| b.invulnerable)
    }

    /// Counts the chain window down; breaks it on expiry (§5).
    pub(crate) fn tick_chain(&mut self) {
        self.chain.frozen = self.chain_frozen();
        if self.chain.frozen || self.chain.count == 0 {
            return;
        }
        self.chain.timer = self.chain.timer.saturating_sub(1);
        if self.chain.timer == 0 {
            self.break_chain(ChainBreakCause::Timeout);
        }
    }

    /// Megablast charge from play (§4). Never while a shockwave is active;
    /// charge beyond capacity becomes unmultiplied score.
    pub(crate) fn add_charge(&mut self, amount: f32) {
        if self.megablast.shockwave.is_some() || amount <= 0.0 {
            return;
        }
        let mb = &mut self.megablast;
        if mb.stocks >= mb.capacity {
            mb.meter = 0.0;
            mb.full = true;
            self.add_score((amount * OVERFLOW_SCORE) as u32);
            return;
        }
        mb.meter += amount;
        let cost = mb.stock_cost as f32;
        while mb.meter >= cost && mb.stocks < mb.capacity {
            mb.meter -= cost;
            mb.stocks += 1;
            self.events
                .push(GameEvent::MegablastReady { stocks: mb.stocks });
        }
        if mb.stocks >= mb.capacity {
            let spill = mb.meter;
            mb.meter = 0.0;
            mb.full = true;
            self.add_score((spill * OVERFLOW_SCORE) as u32);
        }
    }

    /// Graze check for one bullet that missed the core (§5): the first
    /// tick inside `GRAZE_RADIUS + r` while the ship can be hit.
    pub(crate) fn try_graze(&mut self, i: usize) {
        let (px, py) = (self.player.x, self.player.y);
        let b: Bullet = self.enemy_bullets[i];
        let d = (b.x - px).hypot(b.y - py);
        if d < GRAZE_HINT_RADIUS + b.radius {
            self.show_hint(Hint::Graze);
        }
        if b.grazed || d >= GRAZE_RADIUS + b.radius || d <= b.radius + player::CORE_RADIUS {
            return;
        }
        self.enemy_bullets[i].grazed = true;
        self.stats.grazes += 1;
        self.add_charge(GRAZE_CHARGE);
        self.add_score_mult(GRAZE_SCORE);
        self.chain_refresh();
        self.events.push(GameEvent::Graze {
            x: b.x,
            y: b.y,
            total: self.stats.grazes,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{BulletKind, Input};

    fn in_play() -> Game {
        let mut g = Game::with_seed(1);
        g.state = GameState::Playing(PlayPhase::Waves);
        g.scroll_speed = 0.0;
        g.megablast.capacity = 3;
        g.megablast.stocks = 0;
        g
    }

    fn idle(g: &mut Game, n: u32) {
        for _ in 0..n {
            g.tick(&Input::default(), crate::FIXED_DT);
        }
    }

    fn put(g: &mut Game, dx: f32, dy: f32, vy: f32) {
        let (x, y) = (g.player.x + dx, g.player.y + dy);
        g.enemy_bullets
            .push(Bullet::new(BulletKind::Pellet, x, y, 0.0, vy));
    }

    fn grazes(g: &Game) -> usize {
        g.events
            .iter()
            .filter(|e| matches!(e, GameEvent::Graze { .. }))
            .count()
    }

    #[test]
    fn graze_once_per_bullet_and_never_while_invulnerable() {
        let mut g = in_play();
        put(&mut g, 15.0, 0.0, 0.0);
        idle(&mut g, 30);
        assert_eq!(grazes(&g), 1);
        assert_eq!(g.megablast.meter, GRAZE_CHARGE);
        assert_eq!(g.score, GRAZE_SCORE);
        let mut g = in_play();
        g.player.invuln = 60;
        put(&mut g, 15.0, 0.0, 0.0);
        idle(&mut g, 30);
        assert_eq!(grazes(&g), 0);
    }

    #[test]
    fn graze_then_hit_counts_both_and_a_direct_hit_does_not_graze() {
        // Crosses the graze band on one tick, the core on the next.
        let mut g = in_play();
        put(&mut g, 0.0, -22.0, 120.0 * 14.0);
        idle(&mut g, 1);
        assert_eq!(grazes(&g), 1);
        assert_eq!(g.player.hull, g.player.max_hull);
        idle(&mut g, 1);
        assert_eq!(g.player.hull, g.player.max_hull - 1);
        let mut g = in_play();
        put(&mut g, 0.0, 0.0, 0.0);
        idle(&mut g, 1);
        assert_eq!((grazes(&g), g.player.hull), (0, g.player.max_hull - 1));
    }

    #[test]
    fn multiplier_steps_at_the_thresholds() {
        for (below, at, m) in [(9, 10, 2), (24, 25, 3), (49, 50, 4), (99, 100, 5)] {
            assert_eq!(multiplier_for(below), m - 1);
            assert_eq!(multiplier_for(at), m);
        }
        let mut g = in_play();
        g.chain_add(9);
        g.chain_add(1);
        assert!(g.events.iter().any(|e| matches!(
            e,
            GameEvent::ChainMilestone {
                count: 10,
                multiplier: 2
            }
        )));
        g.chain_add(190);
        let milestones: Vec<u32> = g
            .events
            .iter()
            .filter_map(|e| match e {
                GameEvent::ChainMilestone { count, .. } => Some(*count),
                _ => None,
            })
            .collect();
        assert_eq!(milestones, vec![10, 25, 50, 100, 200]);
    }

    #[test]
    fn chain_window_is_480_ticks_and_freezes() {
        let mut g = in_play();
        g.chain_add(3);
        idle(&mut g, 479);
        assert_eq!(g.chain.count, 3);
        idle(&mut g, 1);
        assert_eq!(g.chain.count, 0);
        assert!(g.events.iter().any(|e| matches!(
            e,
            GameEvent::ChainBroken {
                count: 3,
                cause: ChainBreakCause::Timeout
            }
        )));
        // Frozen during hitstop, gates and boss transitions.
        let mut g = in_play();
        g.chain_add(3);
        g.add_hitstop(100);
        idle(&mut g, 100);
        assert_eq!(g.chain.timer, CHAIN_WINDOW);
        for phase in [
            PlayPhase::BossGate,
            PlayPhase::MidBossGate,
            PlayPhase::BossWarning,
        ] {
            // Gates open onto the WARNING on their own; both freeze.
            g.set_state(GameState::Playing(phase));
            idle(&mut g, 200);
            assert_eq!(g.chain.count, 3, "{phase:?}");
            assert!(g.chain.frozen);
        }
        g.state = GameState::Playing(PlayPhase::Boss);
        let mut boss = crate::game::warden::new_warden();
        boss.invulnerable = true;
        g.player.invuln = u16::MAX;
        g.boss = Some(boss);
        idle(&mut g, 600);
        assert_eq!(g.chain.count, 3, "phase transition");
    }

    #[test]
    fn credits_are_never_multiplied() {
        let mut g = in_play();
        g.chain_add(100);
        let id = g.next_id();
        g.enemies.push(crate::game::enemies::spawn(
            id,
            crate::levels::EnemyKind::Mote,
            300.0,
            300.0,
            0.0,
            0.0,
        ));
        g.damage_enemy(0, 100.0);
        assert_eq!(g.score, 500, "kill score ×5");
        let chips: u32 = g.pickups.iter().map(|p| p.value).sum();
        assert_eq!(chips, 3);
    }

    #[test]
    fn overflow_turns_into_score() {
        let mut g = in_play();
        g.megablast.capacity = 1;
        g.add_charge(900.0);
        assert_eq!(g.megablast.stocks, 1);
        assert_eq!(g.score, 500);
        assert!(g.megablast.full);
    }
}
