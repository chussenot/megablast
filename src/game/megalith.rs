//! The Megalith (§10.4), S3's final boss: three phases, two pylons and
//! two cannons (they fire only in P1), the Meridian Pillars and the
//! Overload. Times are loop ticks (120 per second).

use super::boss::{Boss, PartKind, ENTRANCE_Y};
use super::patterns::{aim, defs, DOWN};
use super::telegraph::{Telegraph, TelegraphShape};
use super::Game;
use crate::events::{CancelCause, GameEvent};
use crate::levels::{BossKind, PatternId};

/// Balance pass (simbot): §10.4 values ×0.6; the expert fight ran 109 s vs 45–58.
pub const PHASE_HP: [f32; 3] = [3360.0, 4080.0, 3360.0];
pub const PART_HP: f32 = 700.0;
pub const CORE_RADIUS: f32 = 40.0;
pub const PART_RADIUS: f32 = 22.0;
/// Parts 0–1 are the pylons, 2–3 the cannons.
pub const PART_OFFSETS: [(f32, f32); 4] =
    [(-150.0, 10.0), (150.0, 10.0), (-70.0, 100.0), (70.0, 100.0)];
pub const P1_LOOP: u32 = 1080;
pub const LOOP: u32 = 1440;
/// 210 s (§10 table).
pub const TIMEOUT_TICKS: u32 = 210 * 120;
/// The Overload starts when P3 falls to 20% (§10.4) ...
pub const OVERLOAD_FRACTION: f32 = 0.2;
/// ... telegraphs for 1.0 s, then 6.0 s of survival.
pub const OVERLOAD_TELEGRAPH: u16 = 120;
pub const OVERLOAD_TICKS: u16 = OVERLOAD_TELEGRAPH + 720;
/// Rear Guard hatches (B At 100, 300, 500).
pub const HATCHES: [f32; 3] = [100.0, 300.0, 500.0];

const LANCE_P1A: [u32; 6] = [120, 180, 240, 300, 360, 420];
const LANCE_P1B: [u32; 4] = [720, 780, 840, 900];
/// A Lance telegraph leads its triple by 0.35 s.
const LANCE_LEAD: u32 = 42;

pub fn new_megalith() -> Boss {
    let mut b = Boss::new(
        BossKind::Megalith,
        300.0,
        ENTRANCE_Y,
        PHASE_HP[0],
        CORE_RADIUS,
    )
    .with_parts(
        PartKind::MegalithPylon,
        &PART_OFFSETS[..2],
        PART_RADIUS,
        PART_HP,
    )
    .with_parts(
        PartKind::MegalithCannon,
        &PART_OFFSETS[2..],
        PART_RADIUS,
        PART_HP,
    );
    b.phase_count = 3;
    b.timeout_ticks_left = TIMEOUT_TICKS;
    attach(&mut b);
    b
}

pub(crate) fn attach(b: &mut Boss) {
    b.place_parts(&PART_OFFSETS);
    b.hull = vec![
        b.capsule(0.0, 0.0, 0.0, 0.0, 104.0),
        b.capsule(-150.0, -24.0, -150.0, 44.0, 10.0),
        b.capsule(150.0, -24.0, 150.0, 44.0, 10.0),
    ];
}

impl Game {
    /// Starts the Overload when P3 falls to 20%: cancel, invulnerable,
    /// banner (§10.4). Called by the shared boss rules each tick.
    pub(crate) fn check_overload(&mut self) {
        let Some(b) = &mut self.boss else { return };
        let threshold = PHASE_HP[2] * OVERLOAD_FRACTION;
        if b.kind != BossKind::Megalith
            || b.phase != 3
            || b.overload_done
            || b.overload.is_some()
            || b.phase_hp > threshold
        {
            return;
        }
        b.phase_hp = threshold;
        b.overload = Some(OVERLOAD_TICKS);
        b.invulnerable = true;
        b.telegraph = Some(Telegraph::new(OVERLOAD_TELEGRAPH, TelegraphShape::Glow));
        b.pattern = PatternId::MegalithOverload;
        self.events.push(GameEvent::Overload { boss: b.kind });
        self.events.push(GameEvent::BossPattern {
            boss: BossKind::Megalith,
            pattern: PatternId::MegalithOverload,
        });
        self.auto_cancel(CancelCause::Overload);
    }

    /// One Overload tick: the survival spiral and rings, then the boss
    /// core is exposed and the P3 loop restarts at ×1.5 intervals.
    pub(crate) fn megalith_overload(&mut self, b: &mut Boss) {
        let Some(left) = b.overload else { return };
        let t = (OVERLOAD_TICKS - left) as u32;
        if let Some(s) = t.checked_sub(OVERLOAD_TELEGRAPH as u32) {
            let sp = defs::MEGALITH_OVERLOAD_SPIRAL;
            let (x, y) = (b.x, b.y);
            if s.is_multiple_of(sp.every as u32) {
                self.emitter().spiral(&sp, x, y, 0.0, s as f32 / 120.0);
            }
            if s.is_multiple_of(120) {
                let r = defs::MEGALITH_OVERLOAD_RING;
                let a0 = (s / 120) as f32 * std::f32::consts::PI / r.count as f32;
                self.emitter().ring(r.kind, x, y, a0, r.count, r.speed);
            }
        }
        if left > 1 {
            b.overload = Some(left - 1);
            return;
        }
        b.overload = None;
        b.overload_done = true;
        b.invulnerable = false;
        b.since_overload = Some(0);
    }

    pub(crate) fn megalith_timeline(&mut self, b: &mut Boss, since: u32) -> Option<PatternId> {
        match b.phase {
            1 => self.megalith_p1(b, since % P1_LOOP),
            2 => self.megalith_p2(b, since % LOOP, since / LOOP),
            _ => {
                // After the Overload every interval is ×1.5: the loop runs
                // at 2/3 speed, acting once per slowed tick.
                let Some(s) = b.since_overload.as_mut() else {
                    return self.megalith_p3(b, since % LOOP);
                };
                let (first, now, before) = (*s == 0, *s * 2 / 3, s.saturating_sub(1) * 2 / 3);
                *s += 1;
                if !first && now == before {
                    return None;
                }
                self.megalith_p3(b, now % LOOP)
            }
        }
    }

    fn core_fan(&mut self, b: &Boss, angle: f32) {
        let f = defs::MEGALITH_CORE_FAN;
        let (x, y) = (b.x, b.y);
        self.emitter().fan(
            f.kind,
            x,
            y,
            angle,
            f.step_deg.to_radians(),
            f.count,
            f.speed,
        );
    }

    fn pillar(&mut self) {
        let x = self.player.x;
        self.start_beam(&defs::MEGALITH_MERIDIAN, x, 0.0, DOWN);
    }

    fn megalith_p1(&mut self, b: &mut Boss, lt: u32) -> Option<PatternId> {
        let (px, py) = (self.player.x, self.player.y);
        let lat = defs::MEGALITH_LATTICE;
        if (60..=384).contains(&lt) && (lt - 60).is_multiple_of(36) {
            let k = (lt - 60) / 36;
            let shift = if k.is_multiple_of(2) { 0.0 } else { lat.zig };
            for pylon in 0..2 {
                if let Some((x, y)) = b.part_at(pylon) {
                    let row = super::patterns::RowsDef {
                        x0: x + lat.x0,
                        ..lat
                    };
                    self.emitter().rows(&row, y, shift, None);
                }
            }
        }
        // Lances alternate cannons: left on even slots, right on odd.
        let lance = defs::MEGALITH_LANCE;
        for (slot, &t) in LANCE_P1A.iter().chain(&LANCE_P1B).enumerate() {
            let cannon = 2 + slot % 2;
            let Some((cx, cy)) = b.part_at(cannon) else {
                continue;
            };
            if lt + LANCE_LEAD == t {
                b.stream_aim = aim(cx, cy, px, py);
                let shape = TelegraphShape::AimLine {
                    angle: b.stream_aim,
                };
                b.part_telegraph(cannon, Telegraph::new(LANCE_LEAD as u16, shape));
            }
            if lt == t {
                let a = b.stream_aim;
                let step = lance.step_deg.to_radians();
                self.emitter()
                    .fan(lance.kind, cx, cy, a, step, lance.count, lance.speed);
            }
        }
        if lt == 600 || lt == 648 {
            let a = b.aim;
            self.core_fan(b, a);
        }
        match lt {
            0 if b.part_at(0).is_some() || b.part_at(1).is_some() => {
                for pylon in 0..2 {
                    let shape = TelegraphShape::Rows {
                        x0: lat.x0,
                        pitch: lat.pitch,
                        count: lat.count,
                        zig: lat.zig,
                    };
                    b.part_telegraph(pylon, Telegraph::new(60, shape));
                }
                Some(PatternId::MegalithLattice)
            }
            78 if b.part_at(2).is_some() || b.part_at(3).is_some() => {
                Some(PatternId::MegalithLance)
            }
            540 => {
                b.aim = aim(b.x, b.y, px, py);
                let f = defs::MEGALITH_CORE_FAN;
                let shape = TelegraphShape::Fan {
                    angle: b.aim,
                    step: f.step_deg.to_radians(),
                    count: f.count,
                };
                b.telegraph = Some(Telegraph::new(60, shape));
                Some(PatternId::MegalithCoreFan)
            }
            _ => None,
        }
    }

    fn megalith_p2(&mut self, b: &mut Boss, lt: u32, loops: u32) -> Option<PatternId> {
        let ec = defs::MEGALITH_ECLIPSE;
        if (72..504).contains(&lt) && (lt - 72).is_multiple_of(ec.every as u32) {
            let s = (lt - 72) as f32 / 120.0;
            let (x, y) = (b.x, b.y);
            let ccw = super::patterns::SpiralDef {
                deg_per_s: -ec.deg_per_s,
                ..ec
            };
            self.emitter().spiral(&ec, x, y, 0.0, s);
            self.emitter().spiral(&ccw, x, y, 0.0, s);
        }
        if matches!(lt, 576 | 768 | 960) {
            self.pillar();
        }
        if lt == 792 || lt == 984 {
            let a = aim(b.x, b.y, self.player.x, self.player.y);
            self.core_fan(b, a);
        }
        let odd = loops % 2 == 1;
        if odd && lt == 1200 {
            self.hatch_risers(3, &HATCHES, true);
        }
        if odd && lt == 1344 {
            self.hatch_risers(3, &HATCHES, false);
        }
        match lt {
            0 => {
                b.telegraph = Some(Telegraph::new(72, TelegraphShape::Glow));
                Some(PatternId::MegalithEclipse)
            }
            576 => Some(PatternId::MegalithMeridianPillars),
            1200 if odd => Some(PatternId::MegalithRearGuard),
            _ => None,
        }
    }

    fn megalith_p3(&mut self, b: &mut Boss, lt: u32) -> Option<PatternId> {
        let ring = defs::MEGALITH_COLLAPSE_RING;
        let (x, y) = (b.x, b.y);
        if let Some(i) = [60, 156, 252, 348, 444].iter().position(|&t| t == lt) {
            let a0 = (i % 2) as f32 * std::f32::consts::PI / ring.count as f32;
            self.emitter()
                .ring(ring.kind, x, y, a0, ring.count, ring.speed);
        }
        let st = defs::MEGALITH_COLLAPSE_STREAM;
        for start in [120, 264, 408] {
            if lt == start {
                b.stream_aim = aim(x, y, self.player.x, self.player.y);
            }
            let k = lt.wrapping_sub(start);
            if lt >= start
                && k.is_multiple_of(st.gap as u32)
                && k / (st.gap as u32) < st.count as u32
            {
                let a = b.stream_aim;
                self.emitter().shot(st.kind, x, y, a, st.speed);
            }
        }
        let lat = defs::MEGALITH_CORE_LATTICE;
        if (900..=1224).contains(&lt) && (lt - 900).is_multiple_of(36) {
            let shift = if ((lt - 900) / 36).is_multiple_of(2) {
                -lat.zig
            } else {
                lat.zig
            };
            self.emitter().rows(&lat, y, shift, None);
        }
        match lt {
            0 => {
                b.telegraph = Some(Telegraph::new(
                    60,
                    TelegraphShape::Ring {
                        count: ring.count,
                        angle0: 0.0,
                    },
                ));
                Some(PatternId::MegalithCollapse)
            }
            600 => {
                self.pillar();
                Some(PatternId::MegalithMeridianPillar)
            }
            840 => {
                let shape = TelegraphShape::Rows {
                    x0: lat.x0,
                    pitch: lat.pitch,
                    count: lat.count,
                    zig: lat.zig,
                };
                b.telegraph = Some(Telegraph::new(60, shape));
                Some(PatternId::MegalithCoreLattice)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::boss::PHASE_BREAK_TICKS;
    use crate::game::{GameState, Input, PlayPhase};

    fn fight(phase: u8) -> Game {
        let mut g = Game::with_seed(1);
        g.new_run(1);
        g.start_sector(3);
        g.set_state(GameState::Playing(PlayPhase::Boss));
        let mut b = new_megalith();
        b.y = 150.0;
        b.from = (300.0, 150.0);
        b.phase = phase;
        b.phase_hp = PHASE_HP[phase as usize - 1];
        b.phase_max_hp = b.phase_hp;
        if phase > 1 {
            b.t = PHASE_BREAK_TICKS;
        }
        g.boss = Some(b);
        g.player.y = 760.0;
        g.player.invuln = u16::MAX;
        g
    }

    fn idle(g: &mut Game, n: u32) {
        for _ in 0..n {
            g.tick(&Input::default(), crate::FIXED_DT);
        }
    }

    #[test]
    fn phase_loops_fire_their_budgets() {
        let mut g = fight(1);
        idle(&mut g, P1_LOOP);
        assert_eq!(g.telemetry.bullets_fired, 120 + 18 + 18 + 12);
        let mut g = fight(2);
        idle(&mut g, LOOP);
        assert_eq!(g.telemetry.bullets_fired, 144 + 18);
        let mut g = fight(3);
        idle(&mut g, LOOP);
        assert_eq!(g.telemetry.bullets_fired, 165 + 140);
    }

    #[test]
    fn overload_at_20_percent_is_invulnerable_for_its_6_s_within_budget() {
        let mut g = fight(3);
        idle(&mut g, 200);
        g.boss.as_mut().unwrap().phase_hp = PHASE_HP[2] * OVERLOAD_FRACTION - 100.0;
        idle(&mut g, 1);
        let b = g.boss.as_ref().unwrap();
        assert_eq!(
            b.phase_hp,
            PHASE_HP[2] * OVERLOAD_FRACTION,
            "exposed for the final fifth"
        );
        assert!(b.overload.is_some() && b.invulnerable);
        assert!(g.enemy_bullets.is_empty(), "auto-cancel");
        assert!(g
            .events
            .iter()
            .any(|e| matches!(e, GameEvent::Overload { .. })));
        let mut peak = 0;
        for _ in 0..OVERLOAD_TICKS - 2 {
            g.boss.as_mut().unwrap().phase_hp -= 50.0;
            idle(&mut g, 1);
            peak = peak.max(g.enemy_bullets.len());
            assert!(g.boss.as_ref().unwrap().invulnerable);
        }
        assert!(peak <= 220, "Overload peak {peak}");
        g.boss.as_mut().unwrap().phase_hp = PHASE_HP[2] * OVERLOAD_FRACTION;
        idle(&mut g, 2);
        let b = g.boss.as_ref().unwrap();
        assert!(!b.invulnerable && b.overload.is_none());
        assert_eq!(g.state, GameState::Playing(PlayPhase::Boss));
    }

    #[test]
    fn defeat_after_the_overload_goes_to_victory_with_no_lost_pickups() {
        let mut g = fight(3);
        g.boss.as_mut().unwrap().phase_hp = 0.0;
        idle(&mut g, (OVERLOAD_TICKS + 30) as u32);
        assert!(g.boss.as_ref().unwrap().overload_done);
        g.boss.as_mut().unwrap().phase_hp = 0.0;
        let mut n = 0;
        while g.state != GameState::Victory {
            idle(&mut g, 1);
            n += 1;
            assert!(n < 3000, "stuck in {:?}", g.state);
        }
        assert!(g.pickups.is_empty());
    }
}
