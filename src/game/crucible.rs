//! The Crucible (§10.3), S2's boss: three phases, two ladle arms, beams,
//! Heavies, a Riser hatch and the Slag Column. Times are loop ticks
//! (120 per second).

use super::boss::{Boss, PartKind, ENTRANCE_Y, PHASE_BREAK_TICKS};
use super::bullets::{BeamKind, BulletKind};
use super::patterns::{aim, defs, PourDef, DOWN};
use super::telegraph::{Telegraph, TelegraphShape};
use super::Game;
use crate::levels::{BossKind, PatternId};

/// Balance pass (simbot): §10.3 values ×0.8; the expert fight ran 55 s vs 35–45.
pub const PHASE_HP: [f32; 3] = [2400.0, 2720.0, 2240.0];
pub const ARM_HP: f32 = 500.0;
pub const CORE_RADIUS: f32 = 34.0;
pub const ARM_RADIUS: f32 = 24.0;
pub const ARM_X: f32 = 110.0;
pub const ARM_Y: f32 = 40.0;
/// Pincer Pour: the arms slide in to ±70 while the beams are active.
pub const PINCER_ARM_X: f32 = 70.0;
pub const P1_LOOP: u32 = 1080;
pub const LOOP: u32 = 1440;
/// 150 s (§10 table).
pub const TIMEOUT_TICKS: u32 = 150 * 120;
/// Riser Drop hatches (B At 100, 300, 500).
pub const HATCHES: [f32; 3] = [100.0, 300.0, 500.0];

/// Pincer beams are active over [ACTIVE_START, ACTIVE_END) of the P2 loop.
const PINCER_ON: u32 = 96;
const PINCER_OFF: u32 = 456;
/// The arms return to ±110 over this long after the beams.
const PINCER_RETURN: u32 = 120;

pub fn new_crucible() -> Boss {
    let offsets = [(-ARM_X, ARM_Y), (ARM_X, ARM_Y)];
    let mut b = Boss::new(
        BossKind::Crucible,
        300.0,
        ENTRANCE_Y,
        PHASE_HP[0],
        CORE_RADIUS,
    )
    .with_parts(PartKind::CrucibleArm, &offsets, ARM_RADIUS, ARM_HP);
    b.phase_count = 3;
    b.timeout_ticks_left = TIMEOUT_TICKS;
    attach(&mut b);
    b
}

/// Arm half-spread at phase time `t` (the P2 pincer slide).
fn arm_x(b: &Boss) -> f32 {
    if b.phase != 2 || b.t < PHASE_BREAK_TICKS {
        return ARM_X;
    }
    let lt = (b.t - PHASE_BREAK_TICKS) % LOOP;
    let span = ARM_X - PINCER_ARM_X;
    match lt {
        t if t < PINCER_ON => ARM_X,
        t if t < PINCER_OFF => {
            ARM_X - span * (t - PINCER_ON) as f32 / (PINCER_OFF - PINCER_ON) as f32
        }
        t if t < PINCER_OFF + PINCER_RETURN => {
            PINCER_ARM_X + span * (t - PINCER_OFF) as f32 / PINCER_RETURN as f32
        }
        _ => ARM_X,
    }
}

pub(crate) fn attach(b: &mut Boss) {
    let ax = arm_x(b);
    b.place_parts(&[(-ax, ARM_Y), (ax, ARM_Y)]);
    b.hull = vec![b.capsule(-60.0, -10.0, 60.0, -10.0, 50.0)];
}

/// The outward pour of arm `i` (0 = left): the pincer pour mirrored.
fn outward(i: usize) -> PourDef {
    let p = defs::CRUCIBLE_PINCER_POUR;
    if i == 0 {
        PourDef {
            vx_lo: -p.vx_hi,
            vx_hi: -p.vx_lo,
            ..p
        }
    } else {
        p
    }
}

impl Game {
    pub(crate) fn crucible_timeline(&mut self, b: &mut Boss, since: u32) -> Option<PatternId> {
        match b.phase {
            1 => self.crucible_p1(b, since % P1_LOOP),
            2 => self.crucible_p2(b, since % LOOP),
            _ => self.crucible_p3(b, since % LOOP),
        }
    }

    /// Bullet `k` of a stratified pour from (x, y) (§10.3).
    fn pour(&mut self, p: &PourDef, x: f32, y: f32, k: u32) {
        let u = self.rand_u();
        self.emitter().pour(p, x, y, k, u);
    }

    /// The Furnace Fan: 8 Pellets straddling the locked aim.
    fn furnace_fan(&mut self, b: &Boss) {
        let f = defs::CRUCIBLE_FURNACE_FAN;
        let (x, y, a) = (b.x, b.y, b.aim);
        self.emitter()
            .fan(f.kind, x, y, a, f.step_deg.to_radians(), f.count, f.speed);
    }

    /// One Needle of an aimed stream at stream tick `k` (locked aim).
    fn stream(&mut self, b: &Boss, s: &super::patterns::StreamDef, k: u32) {
        if k.is_multiple_of(s.gap as u32) && k / (s.gap as u32) < s.count as u32 {
            let (x, y, a) = (b.x, b.y, b.stream_aim);
            self.emitter().shot(s.kind, x, y, a, s.speed);
        }
    }

    fn lock_aim(&self, b: &Boss) -> f32 {
        aim(b.x, b.y, self.player.x, self.player.y)
    }

    fn fan_telegraph(&self, b: &mut Boss, d: u16) {
        let f = defs::CRUCIBLE_FURNACE_FAN;
        b.aim = self.lock_aim(b);
        b.telegraph = Some(Telegraph::new(
            d,
            TelegraphShape::Fan {
                angle: b.aim,
                step: f.step_deg.to_radians(),
                count: f.count,
            },
        ));
    }

    /// A Slag Column locked to the player core's x.
    fn slag_column(&mut self) {
        let x = self.player.x;
        self.start_beam(&defs::CRUCIBLE_SLAG_COLUMN, x, 0.0, DOWN);
    }

    fn crucible_p1(&mut self, b: &mut Boss, lt: u32) -> Option<PatternId> {
        let pour = defs::CRUCIBLE_SLAG_POUR;
        let arms = |b: &Boss| [b.part_at(0), b.part_at(1)];
        // 20 Orbs per arm from 0.6 s.
        let k = lt.wrapping_sub(72) / pour.every as u32;
        if lt >= 72 && k < 20 && (lt - 72).is_multiple_of(pour.every as u32) {
            for (x, y) in arms(b).into_iter().flatten() {
                self.pour(&pour, x, y, k);
            }
        }
        if lt == 468 || lt == 498 {
            let speed = defs::CRUCIBLE_LADLE.speed;
            let (px, py) = (self.player.x, self.player.y);
            for (x, y) in arms(b).into_iter().flatten() {
                self.emitter()
                    .shot(BulletKind::Heavy, x, y, aim(x, y, px, py), speed);
            }
        }
        if matches!(lt, 756 | 792 | 828) {
            self.furnace_fan(b);
        }
        match lt {
            0 if arms(b).iter().any(Option::is_some) => {
                arm_flash(b, 72);
                Some(PatternId::CrucibleSlagPour)
            }
            408 if arms(b).iter().any(Option::is_some) => {
                arm_flash(b, 60);
                Some(PatternId::CrucibleLadleToss)
            }
            696 => {
                self.fan_telegraph(b, 60);
                Some(PatternId::CrucibleFurnaceFan)
            }
            _ => None,
        }
    }

    fn crucible_p2(&mut self, b: &mut Boss, lt: u32) -> Option<PatternId> {
        // The pincer beams follow their sliding arms.
        let arms = [b.part_at(0), b.part_at(1)];
        for beam in self.beams.iter_mut().filter(|m| m.kind == BeamKind::Line) {
            let side = usize::from(beam.x0 > 300.0);
            if let Some((x, y)) = arms[side] {
                beam.x0 = x;
                beam.y0 = y;
            }
        }
        if lt == 0 {
            for (x, y) in arms.into_iter().flatten() {
                self.start_beam(&defs::CRUCIBLE_PINCER_BEAM, x, y, DOWN);
            }
        }
        let st = defs::CRUCIBLE_PINCER_STREAM;
        for start in [144, 240, 336, 432] {
            if lt == start {
                b.stream_aim = self.lock_aim(b);
            }
            if lt >= start {
                self.stream(b, &st, lt - start);
            }
        }
        let pour = defs::CRUCIBLE_PINCER_POUR;
        if (PINCER_ON..PINCER_OFF).contains(&lt)
            && (lt - PINCER_ON).is_multiple_of(pour.every as u32)
        {
            let k = (lt - PINCER_ON) / pour.every as u32;
            for (i, arm) in arms.into_iter().enumerate() {
                if let Some((x, y)) = arm {
                    let out = if i == 0 { -30.0 } else { 30.0 };
                    self.pour(&outward(i), x + out, y, k);
                }
            }
        }
        if lt == 516 {
            self.hatch_risers(2, &HATCHES, true);
        }
        if lt == 660 {
            self.hatch_risers(2, &HATCHES, false);
        }
        let rivet = defs::CRUCIBLE_RIVET_STREAM;
        for start in [732, 804, 876, 948] {
            if lt == start - 36 {
                b.stream_aim = self.lock_aim(b);
                b.telegraph = Some(Telegraph::new(
                    36,
                    TelegraphShape::AimLine {
                        angle: b.stream_aim,
                    },
                ));
            }
            if lt >= start {
                self.stream(b, &rivet, lt - start);
            }
        }
        match lt {
            0 => Some(PatternId::CruciblePincerPour),
            516 => Some(PatternId::CrucibleRiserDrop),
            588 => {
                b.telegraph = Some(Telegraph::new(72, TelegraphShape::Glow));
                None
            }
            696 => Some(PatternId::CrucibleRivetStream),
            1032 => {
                self.slag_column();
                Some(PatternId::CrucibleSlagColumn)
            }
            _ => None,
        }
    }

    fn crucible_p3(&mut self, b: &mut Boss, lt: u32) -> Option<PatternId> {
        let ring = defs::CRUCIBLE_MELTDOWN_RING;
        if let Some(i) = [60, 144, 228, 312, 396].iter().position(|&t| t == lt) {
            let a0 = if i % 2 == 0 { 9f32 } else { -9.0 }.to_radians();
            let (x, y) = (b.x, b.y);
            self.emitter()
                .ring(ring.kind, x, y, a0, ring.count, ring.speed);
        }
        if matches!(lt, 576 | 612 | 648) {
            self.furnace_fan(b);
        }
        let rivet = defs::CRUCIBLE_RIVET_STREAM;
        for start in [720, 792] {
            if lt == start {
                b.stream_aim = self.lock_aim(b);
            }
            if lt >= start {
                self.stream(b, &rivet, lt - start);
            }
        }
        let pour = defs::CRUCIBLE_SLAG_POUR;
        if (1128..1366).contains(&lt) && (lt - 1128).is_multiple_of(pour.every as u32) {
            let (x, y) = (b.x, b.y);
            self.pour(&pour, x, y, (lt - 1128) / pour.every as u32);
        }
        match lt {
            0 => {
                b.telegraph = Some(Telegraph::new(
                    60,
                    TelegraphShape::Ring {
                        count: ring.count,
                        angle0: 9f32.to_radians(),
                    },
                ));
                Some(PatternId::CrucibleMeltdownRings)
            }
            516 => {
                self.fan_telegraph(b, 60);
                Some(PatternId::CrucibleFanStream)
            }
            840 => {
                self.slag_column();
                Some(PatternId::CrucibleSlagColumn)
            }
            1056 => {
                b.telegraph = Some(Telegraph::new(72, TelegraphShape::Glow));
                Some(PatternId::CrucibleCoreSlag)
            }
            _ => None,
        }
    }
}

fn arm_flash(b: &mut Boss, d: u16) {
    for i in 0..2 {
        b.part_telegraph(i, Telegraph::new(d, TelegraphShape::Flash));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{GameState, Input, PlayPhase};

    fn fight(phase: u8) -> Game {
        let mut g = Game::with_seed(1);
        g.new_run(1);
        g.start_sector(2);
        g.set_state(GameState::Playing(PlayPhase::Boss));
        let mut b = new_crucible();
        b.y = 170.0;
        b.from = (300.0, 170.0);
        b.phase = phase;
        b.phase_hp = PHASE_HP[phase as usize - 1];
        b.phase_max_hp = b.phase_hp;
        if phase > 1 {
            b.t = PHASE_BREAK_TICKS;
        }
        if phase == 3 {
            b.parts.iter_mut().for_each(|p| p.alive = false);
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

    fn fired(phase: u8, ticks: u32) -> u64 {
        let mut g = fight(phase);
        idle(&mut g, ticks);
        g.telemetry.bullets_fired
    }

    #[test]
    fn phase_loops_fire_their_budgets() {
        // P1: 40 pour + 4 Heavies + 32 burst Pellets + 24 fan = 100.
        assert_eq!(fired(1, P1_LOOP), 100);
        // P2: 52 pincer bullets + 20 rivets (Risers fire on their own).
        let mut g = fight(2);
        idle(&mut g, LOOP);
        let risers = g
            .events
            .iter()
            .filter(|e| matches!(e, crate::events::GameEvent::EnemySpawned { .. }))
            .count();
        assert_eq!(risers, 3);
        // P3: 100 ring + 34 fan/stream + 17 slag.
        assert_eq!(fired(3, LOOP), 151);
    }

    #[test]
    fn third_phase_breaks_the_arms_off_without_a_bonus() {
        let mut g = fight(2);
        idle(&mut g, 300);
        let score = g.score;
        g.boss.as_mut().unwrap().phase_hp = -5000.0;
        idle(&mut g, 20);
        let b = g.boss.as_ref().unwrap();
        assert_eq!((b.phase, b.phase_hp), (3, PHASE_HP[2]), "no carry-over");
        assert!(b.parts.iter().all(|p| !p.alive));
        assert!(!g
            .events
            .iter()
            .any(|e| matches!(e, crate::events::GameEvent::BossPartDestroyed { .. })));
        assert!(g.score - score < 5000);
    }

    #[test]
    fn pillars_lock_to_the_player_and_beams_ride_the_arms() {
        let mut g = fight(2);
        idle(&mut g, 200);
        let b = g.boss.as_ref().unwrap();
        let beams: Vec<f32> = g.beams.iter().map(|m| m.x0).collect();
        assert_eq!(beams.len(), 2);
        assert!((beams[0] - b.parts[0].x).abs() < 1.0 && b.parts[0].x > 300.0 - ARM_X);
        g.player.x = 123.0;
        idle(&mut g, 1032 - 200 + 1);
        assert!(g
            .beams
            .iter()
            .any(|m| m.kind == BeamKind::Pillar && m.x0 == 123.0));
    }
}
