//! The Sentinel and Sentinel Mk II (§10.1), the S2 / S3 mid-boss: one
//! phase, two wings, a 6 s loop, a 20 s escape timeout. Times are loop
//! ticks (120 per second).

use super::boss::{Boss, PartKind, ENTRANCE_Y};
use super::patterns::{aim, defs, DOWN};
use super::telegraph::{Telegraph, TelegraphShape};
use super::Game;
use crate::levels::{BossKind, PatternId};

pub const CORE_HP: f32 = 1800.0;
pub const MK2_CORE_HP: f32 = 3000.0;
pub const WING_HP: f32 = 250.0;
pub const MK2_WING_HP: f32 = 400.0;
pub const CORE_RADIUS: f32 = 26.0;
pub const WING_RADIUS: f32 = 16.0;
pub const WING_OFFSETS: [(f32, f32); 2] = [(-50.0, 8.0), (50.0, 8.0)];
pub const LOOP: u32 = 720;
/// 20 s, then it escapes upward (§10.1).
pub const TIMEOUT_TICKS: u32 = 20 * 120;
/// Crossfire bursts: (start, wing), alternating L, R, L, R.
const CROSSFIRE: [(u32, usize); 4] = [(36, 0), (96, 1), (156, 0), (216, 1)];
/// Bloom rings at 2.8 s and 3.1 s (the second rotated half a step).
const BLOOM: [u32; 2] = [336, 372];
/// Wing Sweep: 7 Pellets per wing, 4.0–4.7 s.
const SWEEP_START: u32 = 480;
const SWEEP_EVERY: u32 = 14;

/// A Sentinel (or Mk II) above the field, ready for its WARNING.
pub fn new_sentinel(kind: BossKind) -> Boss {
    let mk2 = kind == BossKind::SentinelMk2;
    let (core, wing) = if mk2 {
        (MK2_CORE_HP, MK2_WING_HP)
    } else {
        (CORE_HP, WING_HP)
    };
    let mut b = Boss::new(kind, 300.0, ENTRANCE_Y, core, CORE_RADIUS).with_parts(
        PartKind::SentinelWing,
        &WING_OFFSETS,
        WING_RADIUS,
        wing,
    );
    b.timeout_ticks_left = TIMEOUT_TICKS;
    attach(&mut b);
    b
}

pub(crate) fn attach(b: &mut Boss) {
    b.place_parts(&WING_OFFSETS);
    b.hull = vec![b.capsule(-20.0, -4.0, 20.0, -4.0, 28.0)];
}

impl Game {
    pub(crate) fn sentinel_timeline(&mut self, b: &mut Boss, since: u32) -> Option<PatternId> {
        let lt = since % LOOP;
        let (px, py) = (self.player.x, self.player.y);
        let mut started = None;
        let flash = |b: &mut Boss, d: u16| {
            for w in 0..2 {
                b.part_telegraph(w, Telegraph::new(d, TelegraphShape::Flash));
            }
        };
        match lt {
            0 => {
                flash(b, 36);
                started = Some(PatternId::SentinelCrossfire);
            }
            276 => {
                let count = bloom(b.kind).count;
                b.telegraph = Some(Telegraph::new(
                    60,
                    TelegraphShape::Ring { count, angle0: 0.0 },
                ));
                started = Some(PatternId::SentinelBloom);
            }
            432 => {
                flash(b, 48);
                started = Some(PatternId::SentinelWingSweep);
            }
            _ => {}
        }
        let st = defs::SENTINEL_CROSSFIRE;
        for (start, wing) in CROSSFIRE {
            let Some((wx, wy)) = b.part_at(wing) else {
                continue;
            };
            let k = lt.wrapping_sub(start);
            if lt >= start
                && k.is_multiple_of(st.gap as u32)
                && k / (st.gap as u32) < st.count as u32
            {
                if k == 0 {
                    b.stream_aim = aim(wx, wy, px, py);
                }
                let a = b.stream_aim;
                self.emitter().shot(st.kind, wx, wy, a, st.speed);
            }
        }
        if let Some(i) = BLOOM.iter().position(|&t| t == lt) {
            let r = bloom(b.kind);
            let half = std::f32::consts::PI / r.count as f32;
            let (x, y) = (b.x, b.y);
            self.emitter()
                .ring(r.kind, x, y, half * i as f32, r.count, r.speed);
        }
        let sw = defs::SENTINEL_WING_SWEEP;
        if lt >= SWEEP_START && (lt - SWEEP_START).is_multiple_of(SWEEP_EVERY) {
            let k = (lt - SWEEP_START) / SWEEP_EVERY;
            if k < sw.count as u32 {
                let half = sw.step_deg.to_radians() * (sw.count as f32 - 1.0) / 2.0;
                let step = sw.step_deg.to_radians() * k as f32;
                // The left wing sweeps outer-left → inward, the right mirrors it.
                for (wing, a) in [(0, DOWN + half - step), (1, DOWN - half + step)] {
                    if let Some((wx, wy)) = b.part_at(wing) {
                        self.emitter().shot(sw.kind, wx, wy, a, sw.speed);
                    }
                }
            }
        }
        started
    }
}

fn bloom(kind: BossKind) -> super::patterns::RingDef {
    if kind == BossKind::SentinelMk2 {
        defs::SENTINEL_MK2_BLOOM
    } else {
        defs::SENTINEL_BLOOM
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{GameState, Input, PlayPhase};

    pub(crate) fn fight(kind: BossKind) -> Game {
        let mut g = Game::with_seed(1);
        g.new_run(1);
        g.start_sector(if kind == BossKind::Sentinel { 2 } else { 3 });
        g.set_state(GameState::Playing(PlayPhase::MidBoss));
        let mut b = new_sentinel(kind);
        b.y = 170.0;
        b.from = (300.0, 170.0);
        g.boss = Some(b);
        g.player.y = 760.0;
        g
    }

    fn idle(g: &mut Game, n: u32) {
        for _ in 0..n {
            g.tick(&Input::default(), crate::FIXED_DT);
        }
    }

    #[test]
    fn one_loop_fires_its_budget_and_dead_wings_fall_silent() {
        for (kind, bloom) in [(BossKind::Sentinel, 32), (BossKind::SentinelMk2, 48)] {
            let mut g = fight(kind);
            g.player.invuln = u16::MAX;
            idle(&mut g, LOOP);
            assert_eq!(g.telemetry.bullets_fired, 12 + bloom + 14, "{kind:?}");
            let mut g = fight(kind);
            g.player.invuln = u16::MAX;
            g.boss.as_mut().unwrap().parts[0].hp = 0.0;
            idle(&mut g, LOOP);
            assert_eq!(g.telemetry.bullets_fired, 6 + bloom + 7, "{kind:?}");
        }
    }

    #[test]
    fn escapes_after_20_s_and_scrolling_resumes() {
        let mut g = fight(BossKind::Sentinel);
        g.player.invuln = u16::MAX;
        g.scheduler.held = true;
        idle(&mut g, TIMEOUT_TICKS + 2);
        assert_eq!(g.state, GameState::Playing(PlayPhase::BossDefeated));
        assert!(g
            .events
            .iter()
            .any(|e| matches!(e, crate::events::GameEvent::BossTimeout { .. })));
        let mut n = 0;
        while g.state != GameState::Playing(PlayPhase::Waves) {
            idle(&mut g, 1);
            n += 1;
            assert!(n < 600, "the escape never ended");
        }
        assert!(g.boss.is_none() && !g.scheduler.held);
        assert!(g.pickups.is_empty());
    }

    #[test]
    fn kill_pays_the_bounty_by_vacuum_and_resumes_the_waves() {
        let mut g = fight(BossKind::SentinelMk2);
        g.player.invuln = u16::MAX;
        idle(&mut g, 300);
        let before = (g.credits, g.score);
        g.boss.as_mut().unwrap().phase_hp = 0.0;
        let mut n = 0;
        while g.state != GameState::Playing(PlayPhase::Waves) {
            idle(&mut g, 1);
            n += 1;
            assert!(n < 600);
        }
        assert!(g.credits - before.0 >= 200, "bounty vacuumed");
        assert!(g.score - before.1 >= 30_000);
        assert!(g.pickups.is_empty());
    }
}
