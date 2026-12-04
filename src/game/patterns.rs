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
