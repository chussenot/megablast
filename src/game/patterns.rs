//! Bullet emission and the pattern primitives (§8, §15 step 8). Every
//! enemy and boss bullet goes through `Emitter`, which applies the engine
//! cap and the anti-telefrag rule and counts both in telemetry.

use super::bullets::{Bullet, BulletKind};
use super::telemetry::Telemetry;

/// Engine cap on enemy bullets (§8, §14).
pub const MAX_ENEMY_BULLETS: usize = 300;
/// A bullet spawning this close to the player core is skipped (§8 rule 2).
pub const TELEFRAG_RADIUS: f32 = 24.0;

/// Direction of angle `a` (0 = up, clockwise): `(sin a, −cos a)`.
pub fn dir(a: f32) -> (f32, f32) {
    (a.sin(), -a.cos())
}

/// The angle from (x, y) toward (tx, ty).
pub fn aim(x: f32, y: f32, tx: f32, ty: f32) -> f32 {
    (tx - x).atan2(-(ty - y))
}

/// Straight down.
pub const DOWN: f32 = std::f32::consts::PI;

/// Writes bullets for one emitter, enforcing the §8 fairness rules.
pub struct Emitter<'a> {
    pub bullets: &'a mut Vec<Bullet>,
    pub telemetry: &'a mut Telemetry,
    /// The player core.
    pub player: (f32, f32),
}

impl Emitter<'_> {
    /// One bullet from (x, y) at `angle` and `speed`. Returns whether it
    /// was created (skipped at the cap or within 24 px of the core).
    pub fn shot(&mut self, kind: BulletKind, x: f32, y: f32, angle: f32, speed: f32) -> bool {
        let (dx, dy) = dir(angle);
        self.with_velocity(kind, x, y, dx * speed, dy * speed)
    }

    pub fn with_velocity(&mut self, kind: BulletKind, x: f32, y: f32, vx: f32, vy: f32) -> bool {
        self.telemetry.bullets_fired += 1;
        if self.bullets.len() >= MAX_ENEMY_BULLETS {
            self.telemetry.cap_skips += 1;
            return false;
        }
        if (x - self.player.0).hypot(y - self.player.1) < TELEFRAG_RADIUS {
            self.telemetry.telefrag_skips += 1;
            return false;
        }
        self.bullets.push(Bullet::new(kind, x, y, vx, vy));
        self.telemetry.peak_bullets = self.telemetry.peak_bullets.max(self.bullets.len() as u32);
        true
    }

    /// `count` bullets centred on `angle`, `step` apart (odd fans put the
    /// centre bullet on `angle`, even fans straddle it). Returns the count
    /// created.
    #[allow(clippy::too_many_arguments)]
    pub fn fan(
        &mut self,
        kind: BulletKind,
        x: f32,
        y: f32,
        angle: f32,
        step: f32,
        count: u8,
        speed: f32,
    ) -> u16 {
        let c = (count as f32 - 1.0) / 2.0;
        (0..count)
            .filter(|&i| self.shot(kind, x, y, angle + (i as f32 - c) * step, speed))
            .count() as u16
    }

    /// `count` bullets evenly around a circle starting at `angle0`.
    pub fn ring(
        &mut self,
        kind: BulletKind,
        x: f32,
        y: f32,
        angle0: f32,
        count: u8,
        speed: f32,
    ) -> u16 {
        let step = std::f32::consts::TAU / count as f32;
        (0..count)
            .filter(|&i| self.shot(kind, x, y, angle0 + i as f32 * step, speed))
            .count() as u16
    }
}

// ---------------------------------------------------------------------
// The pattern primitives (§15 step 8): data definitions, single-tick
// emitters, and the gap arithmetic the §8 rule 5 tests assert on.
// ---------------------------------------------------------------------

/// A fan of `count` bullets `step_deg` apart.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FanDef {
    pub kind: BulletKind,
    pub count: u8,
    pub step_deg: f32,
    pub speed: f32,
}

/// A ring of `count` bullets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RingDef {
    pub kind: BulletKind,
    pub count: u8,
    pub speed: f32,
}

/// An aimed stream: `count` bullets `gap` ticks apart, aim locked at the
/// first bullet (§8 rule 3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StreamDef {
    pub kind: BulletKind,
    pub count: u8,
    pub gap: u16,
    pub speed: f32,
}

/// `arms` spiral arms, one bullet per arm every `every` ticks, the whole
/// spiral turning `deg_per_s`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpiralDef {
    pub kind: BulletKind,
    pub arms: u8,
    pub every: u16,
    pub deg_per_s: f32,
    pub speed: f32,
}

/// Horizontal rows: bullets at x0 + pitch·i falling at `speed`; a wall
/// removes `gap` adjacent bullets centred on an index; a lattice shifts
/// alternate rows by `zig`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowsDef {
    pub kind: BulletKind,
    pub x0: f32,
    pub pitch: f32,
    pub count: u8,
    pub speed: f32,
    /// Bullets removed around the gap index (0 = a lattice).
    pub gap: u8,
    pub zig: f32,
}

/// A pour: one bullet every `every` ticks with stratified vx in
/// [vx_lo, vx_hi] (σ(k) = 7k mod 20, §10.3), vy from `vy0` accelerating
/// at `ay` up to `vy_max`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PourDef {
    pub kind: BulletKind,
    pub every: u16,
    pub vx_lo: f32,
    pub vx_hi: f32,
    pub vy0: f32,
    pub ay: f32,
    pub vy_max: f32,
}

/// A beam or pillar: telegraph, then active (§8).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BeamDef {
    pub pillar: bool,
    pub width: f32,
    pub telegraph: u16,
    pub active: u16,
}

/// The Heavy shell (§10.3); its burst is `bullets::HEAVY_BURST_*`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeavyDef {
    pub speed: f32,
}

/// Any primitive (the ninth, Spawn, is the scheduler's `Game::spawn_enemy`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Prim {
    Fan(FanDef),
    Ring(RingDef),
    Stream(StreamDef),
    Spiral(SpiralDef),
    Rows(RowsDef),
    Pour(PourDef),
    Beam(BeamDef),
    Heavy(HeavyDef),
}

/// The narrowest clear gap (px) a primitive leaves (§8 rule 5): fans and
/// rings between neighbours at distance `d` from the emitter; rows
/// between neighbours (the squeeze), or the designated gap when
/// `designated`.
pub fn pattern_min_gap(def: &Prim, d: f32) -> f32 {
    let r = |k: BulletKind| k.radius();
    match *def {
        Prim::Fan(f) => {
            let half = (f.step_deg / 2.0).to_radians();
            2.0 * d * half.sin() - 2.0 * r(f.kind)
        }
        Prim::Ring(g) => {
            let half = std::f32::consts::PI / g.count as f32;
            2.0 * d * half.sin() - 2.0 * r(g.kind)
        }
        Prim::Rows(w) => w.pitch - 2.0 * r(w.kind),
        _ => f32::INFINITY,
    }
}

/// The designated gap of a wall: `gap` bullets removed → pitch·(gap+1).
pub fn wall_gap(w: &RowsDef) -> f32 {
    w.pitch * (w.gap as f32 + 1.0) - 2.0 * w.kind.radius()
}

/// A player-core window between two neighbours: clear gap − 2·3 px.
pub fn core_window(clear_gap: f32) -> f32 {
    clear_gap - 2.0 * super::player::CORE_RADIUS
}

/// Total angular width of a fan in degrees.
pub fn fan_width_deg(f: &FanDef) -> f32 {
    f.step_deg * (f.count as f32 - 1.0)
}

impl Emitter<'_> {
    /// One row of `w` at y, shifted by `shift`, missing the `w.gap`
    /// bullets centred on `gap_index` (if any). Returns the count.
    pub fn rows(&mut self, w: &RowsDef, y: f32, shift: f32, gap_index: Option<u8>) -> u16 {
        let half = w.gap as i32 / 2;
        let mut n = 0;
        for i in 0..w.count as i32 {
            if gap_index.is_some_and(|m| (i - m as i32).abs() <= half && w.gap > 0) {
                continue;
            }
            let x = w.x0 + w.pitch * i as f32 + shift;
            n += self.with_velocity(w.kind, x, y, 0.0, w.speed) as u16;
        }
        n
    }

    /// Bullet `k` of a pour from (x, y); `u` ∈ [0.2, 0.8] comes from
    /// `Game.rng`; a negative range pours leftward.
    pub fn pour(&mut self, p: &PourDef, x: f32, y: f32, k: u32, u: f32) -> bool {
        let sigma = (7 * k % 20) as f32;
        let vx = p.vx_lo + (p.vx_hi - p.vx_lo) * (sigma + u) / 20.0;
        if !self.with_velocity(p.kind, x, y, vx, p.vy0) {
            return false;
        }
        if let Some(b) = self.bullets.last_mut() {
            b.ay = p.ay;
            b.vy_max = p.vy_max;
        }
        true
    }

    /// One spiral step at loop time `t_s`: one bullet per arm.
    pub fn spiral(&mut self, s: &SpiralDef, x: f32, y: f32, angle0: f32, t_s: f32) -> u16 {
        let turn = angle0 + (s.deg_per_s * t_s).to_radians();
        let step = std::f32::consts::TAU / s.arms as f32;
        (0..s.arms)
            .filter(|&i| self.shot(s.kind, x, y, turn + i as f32 * step, s.speed))
            .count() as u16
    }
}

/// Every boss and mid-boss primitive constant (§10). Regular enemies
/// read theirs from `levels::SectorDefaults`.
pub mod defs {
    use super::*;
    use BulletKind::*;

    const fn fan(kind: BulletKind, count: u8, step_deg: f32, speed: f32) -> FanDef {
        FanDef {
            kind,
            count,
            step_deg,
            speed,
        }
    }
    const fn ring(kind: BulletKind, count: u8, speed: f32) -> RingDef {
        RingDef { kind, count, speed }
    }
    const fn stream(kind: BulletKind, count: u8, gap: u16, speed: f32) -> StreamDef {
        StreamDef {
            kind,
            count,
            gap,
            speed,
        }
    }
    const fn pillar(telegraph: u16, active: u16) -> BeamDef {
        BeamDef {
            pillar: true,
            width: 300.0,
            telegraph,
            active,
        }
    }

    // Sentinel / Mk II (§10.1).
    pub const SENTINEL_CROSSFIRE: StreamDef = stream(Pellet, 3, 10, 220.0);
    pub const SENTINEL_BLOOM: RingDef = ring(Orb, 16, 130.0);
    pub const SENTINEL_MK2_BLOOM: RingDef = ring(Orb, 24, 130.0);
    /// 7 Pellets swept across 70° in 0.7 s.
    pub const SENTINEL_WING_SWEEP: FanDef = fan(Pellet, 7, 70.0 / 6.0, 200.0);

    // Warden (§10.2).
    pub const WARDEN_GATE_FAN: FanDef = fan(Pellet, 7, 12.0, 200.0);
    pub const WARDEN_POD_STREAM: StreamDef = stream(Needle, 5, 12, 260.0);
    pub const WARDEN_HALO_RING: RingDef = ring(Orb, 20, 120.0);
    pub const WARDEN_SHUTTER_A: RowsDef = RowsDef {
        kind: Orb,
        x0: 14.0,
        pitch: 22.0,
        count: 27,
        speed: 120.0,
        gap: 3,
        zig: 0.0,
    };
    pub const WARDEN_SHUTTER_B: RowsDef = RowsDef {
        x0: 25.0,
        count: 26,
        ..WARDEN_SHUTTER_A
    };
    pub const WARDEN_TWIN_SPIRAL: SpiralDef = SpiralDef {
        kind: Pellet,
        arms: 2,
        every: 12,
        deg_per_s: 140.0,
        speed: 170.0,
    };
    /// 6 Pellets swept across 60°.
    pub const WARDEN_POD_SWEEP: FanDef = fan(Pellet, 6, 12.0, 200.0);

    // Crucible (§10.3).
    pub const CRUCIBLE_SLAG_POUR: PourDef = PourDef {
        kind: Orb,
        every: 14,
        vx_lo: -60.0,
        vx_hi: 60.0,
        vy0: 120.0,
        ay: 40.0,
        vy_max: 220.0,
    };
    pub const CRUCIBLE_LADLE: HeavyDef = HeavyDef { speed: 130.0 };
    pub const CRUCIBLE_FURNACE_FAN: FanDef = fan(Pellet, 8, 10.0, 210.0);
    pub const CRUCIBLE_PINCER_BEAM: BeamDef = BeamDef {
        pillar: false,
        width: 36.0,
        telegraph: 96,
        active: 360,
    };
    pub const CRUCIBLE_PINCER_STREAM: StreamDef = stream(Needle, 3, 18, 280.0);
    pub const CRUCIBLE_PINCER_POUR: PourDef = PourDef {
        kind: Orb,
        every: 18,
        vx_lo: 20.0,
        vx_hi: 90.0,
        vy0: 120.0,
        ay: 0.0,
        vy_max: 120.0,
    };
    pub const CRUCIBLE_RIVET_STREAM: StreamDef = stream(Needle, 5, 8, 300.0);
    pub const CRUCIBLE_SLAG_COLUMN: BeamDef = pillar(120, 72);
    pub const CRUCIBLE_MELTDOWN_RING: RingDef = ring(Orb, 20, 130.0);

    // Megalith (§10.4).
    pub const MEGALITH_LATTICE: RowsDef = RowsDef {
        kind: Pellet,
        x0: -100.0,
        pitch: 40.0,
        count: 6,
        speed: 170.0,
        gap: 0,
        zig: 20.0,
    };
    pub const MEGALITH_LANCE: FanDef = fan(Needle, 3, 6.0, 300.0);
    pub const MEGALITH_CORE_FAN: FanDef = fan(Pellet, 9, 10.0, 190.0);
    pub const MEGALITH_ECLIPSE: SpiralDef = SpiralDef {
        kind: Pellet,
        arms: 3,
        every: 18,
        deg_per_s: 90.0,
        speed: 160.0,
    };
    pub const MEGALITH_MERIDIAN: BeamDef = pillar(120, 72);
    pub const MEGALITH_COLLAPSE_RING: RingDef = ring(Orb, 30, 140.0);
    pub const MEGALITH_COLLAPSE_STREAM: StreamDef = stream(Needle, 5, 10, 300.0);
    pub const MEGALITH_CORE_LATTICE: RowsDef = RowsDef {
        kind: Pellet,
        x0: 40.0,
        pitch: 40.0,
        count: 14,
        speed: 170.0,
        gap: 0,
        zig: 20.0,
    };
    pub const MEGALITH_OVERLOAD_SPIRAL: SpiralDef = SpiralDef {
        kind: Pellet,
        arms: 4,
        every: 12,
        deg_per_s: 120.0,
        speed: 170.0,
    };
    pub const MEGALITH_OVERLOAD_RING: RingDef = ring(Orb, 24, 140.0);

    /// Every boss primitive, for the fairness tests.
    pub const ALL: &[(&str, Prim)] = &[
        ("SENTINEL_CROSSFIRE", Prim::Stream(SENTINEL_CROSSFIRE)),
        ("SENTINEL_BLOOM", Prim::Ring(SENTINEL_BLOOM)),
        ("SENTINEL_MK2_BLOOM", Prim::Ring(SENTINEL_MK2_BLOOM)),
        ("SENTINEL_WING_SWEEP", Prim::Fan(SENTINEL_WING_SWEEP)),
        ("WARDEN_GATE_FAN", Prim::Fan(WARDEN_GATE_FAN)),
        ("WARDEN_POD_STREAM", Prim::Stream(WARDEN_POD_STREAM)),
        ("WARDEN_HALO_RING", Prim::Ring(WARDEN_HALO_RING)),
        ("WARDEN_SHUTTER_A", Prim::Rows(WARDEN_SHUTTER_A)),
        ("WARDEN_SHUTTER_B", Prim::Rows(WARDEN_SHUTTER_B)),
        ("WARDEN_TWIN_SPIRAL", Prim::Spiral(WARDEN_TWIN_SPIRAL)),
        ("WARDEN_POD_SWEEP", Prim::Fan(WARDEN_POD_SWEEP)),
        ("CRUCIBLE_SLAG_POUR", Prim::Pour(CRUCIBLE_SLAG_POUR)),
        ("CRUCIBLE_LADLE", Prim::Heavy(CRUCIBLE_LADLE)),
        ("CRUCIBLE_FURNACE_FAN", Prim::Fan(CRUCIBLE_FURNACE_FAN)),
        ("CRUCIBLE_PINCER_BEAM", Prim::Beam(CRUCIBLE_PINCER_BEAM)),
        (
            "CRUCIBLE_PINCER_STREAM",
            Prim::Stream(CRUCIBLE_PINCER_STREAM),
        ),
        ("CRUCIBLE_PINCER_POUR", Prim::Pour(CRUCIBLE_PINCER_POUR)),
        ("CRUCIBLE_RIVET_STREAM", Prim::Stream(CRUCIBLE_RIVET_STREAM)),
        ("CRUCIBLE_SLAG_COLUMN", Prim::Beam(CRUCIBLE_SLAG_COLUMN)),
        ("CRUCIBLE_MELTDOWN_RING", Prim::Ring(CRUCIBLE_MELTDOWN_RING)),
        ("MEGALITH_LATTICE", Prim::Rows(MEGALITH_LATTICE)),
        ("MEGALITH_LANCE", Prim::Fan(MEGALITH_LANCE)),
        ("MEGALITH_CORE_FAN", Prim::Fan(MEGALITH_CORE_FAN)),
        ("MEGALITH_ECLIPSE", Prim::Spiral(MEGALITH_ECLIPSE)),
        ("MEGALITH_MERIDIAN", Prim::Beam(MEGALITH_MERIDIAN)),
        ("MEGALITH_COLLAPSE_RING", Prim::Ring(MEGALITH_COLLAPSE_RING)),
        (
            "MEGALITH_COLLAPSE_STREAM",
            Prim::Stream(MEGALITH_COLLAPSE_STREAM),
        ),
        ("MEGALITH_CORE_LATTICE", Prim::Rows(MEGALITH_CORE_LATTICE)),
        (
            "MEGALITH_OVERLOAD_SPIRAL",
            Prim::Spiral(MEGALITH_OVERLOAD_SPIRAL),
        ),
        ("MEGALITH_OVERLOAD_RING", Prim::Ring(MEGALITH_OVERLOAD_RING)),
    ];
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::levels;

    /// Every fan and ring the regular roster fires, per sector.
    fn roster() -> Vec<(String, Prim)> {
        let mut out = Vec::new();
        for n in 1..=3u8 {
            let d = levels::defaults(n);
            let fan = |kind, count, step_deg, speed| {
                Prim::Fan(FanDef {
                    kind,
                    count,
                    step_deg,
                    speed,
                })
            };
            out.push((
                format!("S{n} loom"),
                fan(BulletKind::Orb, d.loom_count, d.loom_step_deg, d.loom_speed),
            ));
            out.push((
                format!("S{n} bulwark ring"),
                Prim::Ring(RingDef {
                    kind: BulletKind::Orb,
                    count: d.bulwark_ring,
                    speed: 130.0,
                }),
            ));
            let aimed = fan(
                BulletKind::Pellet,
                d.bulwark_aimed,
                d.bulwark_aimed_step_deg,
                210.0,
            );
            out.push((format!("S{n} bulwark aimed"), aimed));
            let riser_step = if d.riser_count == 2 { 2.0 } else { 1.0 } * d.riser_spread_deg;
            out.push((
                format!("S{n} riser"),
                fan(BulletKind::Pellet, d.riser_count, riser_step, 200.0),
            ));
        }
        out.push((
            "loom curtain".into(),
            Prim::Fan(FanDef {
                kind: BulletKind::Orb,
                count: 7,
                step_deg: 12.0,
                speed: 110.0,
            }),
        ));
        out.extend(defs::ALL.iter().map(|(n, p)| (n.to_string(), *p)));
        out
    }

    #[test]
    fn rings_and_wide_fans_leave_their_gaps_at_250_px() {
        for (name, p) in roster() {
            let gap = pattern_min_gap(&p, 250.0);
            match p {
                Prim::Ring(_) => assert!(gap >= 40.0, "{name}: ring gap {gap}"),
                Prim::Fan(f) if fan_width_deg(&f) > 24.0 => {
                    assert!(gap >= 28.0, "{name}: fan gap {gap}")
                }
                _ => {}
            }
        }
    }

    #[test]
    fn walls_are_closed_but_for_one_gap_and_lattices_stay_threadable() {
        for (name, p) in roster() {
            let Prim::Rows(w) = p else { continue };
            let clear = pattern_min_gap(&p, 0.0);
            if w.gap > 0 {
                assert!(
                    wall_gap(&w) >= 40.0,
                    "{name}: designated gap {}",
                    wall_gap(&w)
                );
                assert!(
                    core_window(clear) <= 6.0,
                    "{name}: squeeze {}",
                    core_window(clear)
                );
                assert!(core_window(wall_gap(&w)) >= 72.0, "{name}");
            } else {
                assert!(clear >= 24.0, "{name}: lattice gap {clear}");
            }
        }
    }

    #[test]
    fn every_bullet_speed_stays_within_90_to_340() {
        for (name, p) in roster() {
            let speed = match p {
                Prim::Fan(f) => f.speed,
                Prim::Ring(r) => r.speed,
                Prim::Stream(s) => s.speed,
                Prim::Spiral(s) => s.speed,
                Prim::Rows(r) => r.speed,
                Prim::Pour(p) => p.vy0.max(p.vy_max),
                Prim::Heavy(h) => h.speed,
                Prim::Beam(_) => continue,
            };
            assert!((90.0..=340.0).contains(&speed), "{name}: {speed}");
        }
    }

    #[test]
    fn a_wall_row_removes_its_gap_and_a_pour_is_stratified() {
        let mut bullets = Vec::new();
        let mut telemetry = Telemetry::default();
        let mut em = Emitter {
            bullets: &mut bullets,
            telemetry: &mut telemetry,
            player: (-100.0, -100.0),
        };
        assert_eq!(em.rows(&defs::WARDEN_SHUTTER_A, 170.0, 0.0, Some(6)), 24);
        let xs: Vec<f32> = em.bullets.iter().map(|b| b.x).collect();
        let widest = xs.windows(2).map(|w| w[1] - w[0]).fold(0.0, f32::max);
        assert_eq!(widest, 88.0, "a 78 px clear gap around x 146");
        em.bullets.clear();
        for k in 0..20 {
            em.pour(&defs::CRUCIBLE_SLAG_POUR, 300.0, 100.0, k, 0.5);
        }
        let mut vx: Vec<f32> = em.bullets.iter().map(|b| b.vx).collect();
        vx.sort_by(f32::total_cmp);
        for (i, v) in vx.iter().enumerate() {
            assert!(
                (v - (-60.0 + 6.0 * (i as f32 + 0.5))).abs() < 1e-3,
                "stratum {i}: {v}"
            );
        }
    }

    #[test]
    fn odd_fans_centre_on_the_aim_and_even_fans_straddle_it() {
        let mut bullets = Vec::new();
        let mut telemetry = Telemetry::default();
        let mut em = Emitter {
            bullets: &mut bullets,
            telemetry: &mut telemetry,
            player: (-100.0, -100.0),
        };
        em.fan(BulletKind::Pellet, 300.0, 100.0, DOWN, 0.2, 7, 200.0);
        assert!(em.bullets.iter().any(|b| b.vx.abs() < 1e-3));
        em.bullets.clear();
        em.fan(BulletKind::Pellet, 300.0, 100.0, DOWN, 0.2, 8, 200.0);
        assert!(em.bullets.iter().all(|b| b.vx.abs() > 1.0));
    }
}
