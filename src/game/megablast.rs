//! The Megablast meter and shockwave (§4) and the kill chain (§5).

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shockwave {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub prev_radius: f32,
    /// Ticks since it started.
    pub ticks: u16,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Megablast {
    /// Partial charge toward the next stock, in charge units.
    pub meter: f32,
    /// Charge per stock (`Sector.stock_cost`).
    pub stock_cost: u32,
    pub stocks: u8,
    pub capacity: u8,
    /// Stocks at capacity: the HUD pulses "FULL".
    pub full: bool,
    pub shockwave: Option<Shockwave>,
}

impl Default for Megablast {
    fn default() -> Self {
        Self {
            meter: 0.0,
            stock_cost: 800,
            stocks: 1,
            capacity: 1,
            full: true,
            shockwave: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chain {
    pub count: u32,
    pub multiplier: u8,
    /// Ticks left before the chain breaks.
    pub timer: u16,
    /// Full window in ticks (480).
    pub window: u16,
    /// Best chain this sector.
    pub best: u32,
    pub frozen: bool,
}

pub const CHAIN_WINDOW: u16 = 480;

impl Default for Chain {
    fn default() -> Self {
        Self {
            count: 0,
            multiplier: 1,
            timer: 0,
            window: CHAIN_WINDOW,
            best: 0,
            frozen: false,
        }
    }
}

/// Chain → score multiplier (§5): 0–9 ×1, 10–24 ×2, 25–49 ×3, 50–99 ×4,
/// 100+ ×5.
pub fn multiplier_for(count: u32) -> u8 {
    match count {
        0..=9 => 1,
        10..=24 => 2,
        25..=49 => 3,
        50..=99 => 4,
        _ => 5,
    }
}

/// The first `ChainMilestone` above `count`: 10, 25, 50, 100, then +100.
pub fn next_milestone(count: u32) -> u32 {
    match count {
        0..=9 => 10,
        10..=24 => 25,
        25..=49 => 50,
        _ => (count / 100 + 1) * 100,
    }
}

/// Charge per stock in sector `n` (§4).
pub fn stock_cost(sector: u8) -> u32 {
    match sector {
        0 | 1 => 800,
        2 => 1200,
        _ => 1600,
    }
}

use super::player::InvulnCause;
use super::Game;
use crate::events::{CancelCause, GameEvent, KillCause};
use crate::levels::EnemyKind;

/// Detonation hitstop (§4).
pub const MEGABLAST_HITSTOP: u8 = 8;
/// Shockwave growth: 0 → 1,000 px at 1,250 px/s (96 ticks).
pub const SHOCKWAVE_MAX: f32 = 1000.0;
pub const SHOCKWAVE_SPEED: f32 = 1250.0;
/// Invulnerability counter at the press: 96 + 36 sim ticks (§4).
pub const MEGABLAST_INVULN: u16 = 132;
/// A cancelled bullet's shard value and score (§4, §11).
pub const MEGABLAST_SHARD: u32 = 2;
pub const CANCEL_SCORE: u32 = 50;
/// The Bulwark takes this fraction of its max HP; others die.
pub const BULWARK_FRACTION: f32 = 0.30;
/// Boss core: fraction of the phase's max HP; parts: of their max HP.
pub const BOSS_CORE_FRACTION: f32 = 0.07;
pub const BOSS_PART_FRACTION: f32 = 0.20;

impl Game {
    /// Starts a Megablast if one may fire (§4 "Input").
    pub(crate) fn try_megablast(&mut self) -> bool {
        let p = &self.player;
        let mb = &self.megablast;
        if mb.stocks == 0 || !p.alive || p.fly_in || mb.shockwave.is_some() {
            return false;
        }
        let (x, y) = (p.x, p.y);
        self.megablast.stocks -= 1;
        self.megablast.full = false;
        self.megablast.shockwave = Some(Shockwave {
            x,
            y,
            radius: 0.0,
            prev_radius: 0.0,
            ticks: 0,
        });
        self.megablast_hit.clear();
        self.player.invuln = self.player.invuln.max(MEGABLAST_INVULN);
        self.player.invuln_cause = Some(InvulnCause::Megablast);
        self.add_hitstop(MEGABLAST_HITSTOP);
        self.events.push(GameEvent::MegablastFired {
            x,
            y,
            stocks_left: self.megablast.stocks,
        });
        if matches!(self.hint, Some((super::Hint::Megablast, _))) {
            self.hint = None;
        }
        true
    }

    /// Grows the shockwave one tick and applies its wavefront (§4).
    pub(crate) fn tick_shockwave(&mut self) {
        let Some(sw) = &mut self.megablast.shockwave else {
            return;
        };
        sw.ticks += 1;
        sw.prev_radius = sw.radius;
        sw.radius = (sw.ticks as f32 * SHOCKWAVE_SPEED / 120.0).min(SHOCKWAVE_MAX);
        let sw = *sw;
        self.shockwave_cancel(&sw);
        self.shockwave_damage(&sw);
        if sw.radius >= SHOCKWAVE_MAX {
            self.megablast.shockwave = None;
            self.events.push(GameEvent::MegablastEnded);
        }
    }

    fn shockwave_cancel(&mut self, sw: &Shockwave) {
        let inside = |x: f32, y: f32, r: f32| (x - sw.x).hypot(y - sw.y) <= sw.radius + r;
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.enemy_bullets)
            .into_iter()
            .partition(|b| inside(b.x, b.y, b.radius));
        self.enemy_bullets = kept;
        if !self.beams.is_empty() {
            for b in std::mem::take(&mut self.beams) {
                self.events.push(GameEvent::BeamEnded { id: b.id });
            }
            self.beam_active.clear();
        }
        if gone.is_empty() {
            return;
        }
        for b in &gone {
            self.drop_shard(b, MEGABLAST_SHARD);
        }
        let n = gone.len() as u32;
        self.add_score_mult(CANCEL_SCORE * n);
        self.cancelled(&gone, CancelCause::Megablast, MEGABLAST_SHARD);
    }

    /// Records a cancel: the tally counter and `BulletsCancelled`.
    pub(crate) fn cancelled(&mut self, gone: &[super::Bullet], cause: CancelCause, each: u32) {
        let count = gone.len() as u16;
        self.stats.cancels += count as u32;
        self.events.push(GameEvent::BulletsCancelled {
            count,
            cause,
            credits: each * count as u32,
            positions: gone.iter().take(300).map(|b| (b.x, b.y, b.kind)).collect(),
        });
    }

    /// Cancels every enemy bullet into 1-credit shards (phase breaks,
    /// Overload, boss and mid-boss defeats, §6.1).
    pub(crate) fn auto_cancel(&mut self, cause: CancelCause) {
        let gone = std::mem::take(&mut self.enemy_bullets);
        for b in &gone {
            self.drop_shard(b, 1);
        }
        if !gone.is_empty() {
            self.cancelled(&gone, cause, 1);
        }
    }

    /// Lethal to every regular kind but the Bulwark (30% of max HP); the
    /// boss core takes 7% of the phase, parts 20%; once each (§4).
    fn shockwave_damage(&mut self, sw: &Shockwave) {
        let reached = |x: f32, y: f32, r: f32| (x - sw.x).hypot(y - sw.y) <= sw.radius + r;
        let mut i = 0;
        while i < self.enemies.len() {
            let e = self.enemies[i];
            if self.megablast_hit.contains(&e.id) || !reached(e.x, e.y, e.radius) {
                i += 1;
                continue;
            }
            self.megablast_hit.push(e.id);
            if e.kind == EnemyKind::Bulwark {
                let en = &mut self.enemies[i];
                en.hp -= en.max_hp * BULWARK_FRACTION;
                en.hit_flash = 4;
                if en.hp > 0.0 {
                    i += 1;
                    continue;
                }
            }
            let e = self.enemies.remove(i);
            self.kill_enemy(e, KillCause::Megablast);
        }
        let Some(boss) = &mut self.boss else { return };
        let core_id = super::BOSS_CORE_ID;
        if !self.megablast_hit.contains(&core_id) && reached(boss.x, boss.y, boss.radius) {
            self.megablast_hit.push(core_id);
            if !boss.invulnerable && boss.overload.is_none() && boss.entrance_progress >= 1.0 {
                boss.phase_hp -= boss.phase_max_hp * BOSS_CORE_FRACTION;
                boss.hit_flash = 4;
            }
        }
        for p in boss.parts.iter_mut().filter(|p| p.alive) {
            let id = core_id + 1 + p.id as u32;
            if !self.megablast_hit.contains(&id) && reached(p.x, p.y, p.radius) {
                self.megablast_hit.push(id);
                p.hp -= p.max_hp * BOSS_PART_FRACTION;
                p.hit_flash = 4;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{enemies, Bullet, BulletKind, GameState, Input, PlayPhase};

    fn in_play(x: f32, y: f32) -> Game {
        let mut g = Game::with_seed(1);
        g.state = GameState::Playing(PlayPhase::Waves);
        g.scroll_speed = 0.0;
        g.player.x = x;
        g.player.y = y;
        g.tick(&Input::default(), crate::FIXED_DT);
        g
    }

    fn blast(g: &mut Game) {
        let press = Input {
            megablast: true,
            ..Input::default()
        };
        g.tick(&press, crate::FIXED_DT);
    }

    fn idle(g: &mut Game, n: u32) {
        for _ in 0..n {
            g.tick(&Input::default(), crate::FIXED_DT);
        }
    }

    #[test]
    fn from_every_corner_the_wave_reaches_1000_at_tick_96_and_cancels_all() {
        for (x, y) in [(16.0, 96.0), (584.0, 96.0), (16.0, 776.0), (584.0, 776.0)] {
            let mut g = in_play(x, y);
            for i in 0..20 {
                for j in 0..14 {
                    let (bx, by) = (i as f32 * 31.0 + 2.0, j as f32 * 58.0 + 2.0);
                    g.enemy_bullets
                        .push(Bullet::new(BulletKind::Orb, bx, by, 0.0, 0.0));
                }
            }
            let n = g.enemy_bullets.len() as u32;
            let credits = g.credits;
            blast(&mut g);
            assert_eq!(g.hitstop, MEGABLAST_HITSTOP);
            idle(&mut g, MEGABLAST_HITSTOP as u32 + 95);
            assert_eq!(g.megablast.shockwave.unwrap().ticks, 95);
            assert!(g.megablast.shockwave.unwrap().radius < SHOCKWAVE_MAX);
            idle(&mut g, 1);
            assert!(g.megablast.shockwave.is_none(), "ends at tick 96");
            assert!(g.enemy_bullets.is_empty(), "100% cancelled from ({x}, {y})");
            idle(&mut g, 400);
            assert!(g.pickups.is_empty());
            assert_eq!(
                g.credits - credits,
                MEGABLAST_SHARD * n,
                "shards = 2 × cancelled"
            );
            assert_eq!(g.score, CANCEL_SCORE * n);
        }
    }

    #[test]
    fn shockwave_kills_pay_no_charge_and_spare_only_the_bulwark() {
        let mut g = in_play(300.0, 700.0);
        g.megablast.capacity = 3;
        for (i, kind) in EnemyKind::ALL.into_iter().enumerate() {
            let id = g.next_id();
            let mut e = enemies::spawn(id, kind, 40.0 + i as f32 * 80.0, 200.0, 0.0, 0.0);
            // Sector 3 HP (×2): still lethal.
            e.hp *= 2.0;
            e.max_hp *= 2.0;
            g.enemies.push(e);
        }
        blast(&mut g);
        idle(&mut g, MEGABLAST_HITSTOP as u32 + 96);
        assert_eq!(g.enemies.len(), 1);
        let bulwark = g.enemies[0];
        assert_eq!(bulwark.kind, EnemyKind::Bulwark);
        assert!((bulwark.hp - bulwark.max_hp * 0.7).abs() < 1.0);
        assert_eq!(g.megablast.meter, 0.0, "no charge from shockwave kills");
        assert_eq!(g.megablast.stocks, 0);
        assert_eq!(g.chain.count, 6, "kills still feed the chain");
    }

    #[test]
    fn needs_a_stock_and_invulnerability_lasts_132_sim_ticks() {
        let mut g = in_play(300.0, 700.0);
        blast(&mut g);
        assert_eq!(g.player.invuln, MEGABLAST_INVULN);
        idle(
            &mut g,
            MEGABLAST_HITSTOP as u32 + MEGABLAST_INVULN as u32 - 1,
        );
        assert!(g.player.invuln > 0);
        idle(&mut g, 1);
        assert_eq!(g.player.invuln, 0);
        // No stock left: nothing happens.
        g.tick(&Input::default(), crate::FIXED_DT);
        blast(&mut g);
        assert!(g.megablast.shockwave.is_none());
    }

    #[test]
    fn a_press_during_hitstop_is_latched() {
        let mut g = in_play(300.0, 700.0);
        g.add_hitstop(10);
        blast(&mut g);
        idle(&mut g, 9);
        assert!(g.megablast.shockwave.is_none());
        idle(&mut g, 1);
        assert!(g.megablast.shockwave.is_some());
    }

    #[test]
    fn death_sets_stocks_to_exactly_one() {
        let mut g = in_play(300.0, 700.0);
        g.megablast.capacity = 3;
        g.megablast.stocks = 3;
        g.megablast.meter = 400.0;
        g.player.hull = 1;
        g.hit_player();
        assert_eq!((g.megablast.stocks, g.megablast.meter), (1, 0.0));
        let mut g = in_play(300.0, 700.0);
        g.megablast.stocks = 0;
        g.player.hull = 1;
        g.hit_player();
        assert_eq!(g.megablast.stocks, 1);
    }
}
