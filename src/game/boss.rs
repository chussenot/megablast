//! Bosses and mid-bosses (§10): phases, parts and contact capsules.

use super::telegraph::Telegraph;
use crate::levels::{BossKind, PatternId};

/// Index of a part in `Boss.parts`.
pub type PartId = u8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PartKind {
    SentinelWing,
    WardenPod,
    CrucibleArm,
    MegalithPylon,
    MegalithCannon,
}

/// A contact-lethal capsule in world coordinates: segment a-b, radius r.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Capsule {
    pub ax: f32,
    pub ay: f32,
    pub bx: f32,
    pub by: f32,
    pub r: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Part {
    pub id: PartId,
    pub kind: PartKind,
    pub x: f32,
    pub y: f32,
    pub prev_x: f32,
    pub prev_y: f32,
    pub radius: f32,
    pub hp: f32,
    pub max_hp: f32,
    pub alive: bool,
    pub hit_flash: u8,
    pub telegraph: Option<Telegraph>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Boss {
    pub kind: BossKind,
    pub x: f32,
    pub y: f32,
    pub prev_x: f32,
    pub prev_y: f32,
    /// Boss-core collider radius.
    pub radius: f32,
    /// 1-based current phase.
    pub phase: u8,
    pub phase_count: u8,
    pub phase_hp: f32,
    pub phase_max_hp: f32,
    pub invulnerable: bool,
    /// Overload ticks left (Megalith P3).
    pub overload: Option<u16>,
    pub pattern: PatternId,
    pub loop_ticks: u32,
    pub telegraph: Option<Telegraph>,
    pub timeout_ticks_left: u32,
    pub hull: Vec<Capsule>,
    pub parts: Vec<Part>,
    pub hit_flash: u8,
    /// 0..1 through WARNING + entrance.
    pub entrance_progress: f32,
    /// 0..1 through the defeat explosion chain.
    pub defeat_progress: f32,
}

// ---------------------------------------------------------------------
// Legacy v1 boss (replaced by the phased bosses in steps S/12).
// ---------------------------------------------------------------------

use super::bullets::{Bullet, BulletKind};
use crate::events::GameEvent;

const LEGACY_HP: f32 = 1200.0;
const LEGACY_RADIUS: f32 = 30.0;
const LEGACY_PATTERN_TICKS: u32 = 240;
const LEGACY_BULLET_SPEED: f32 = 160.0;

impl Boss {
    /// A boss with no parts and one phase of `hp`, at (x, y).
    pub fn new(kind: BossKind, x: f32, y: f32, hp: f32, radius: f32) -> Self {
        Self {
            kind,
            x,
            y,
            prev_x: x,
            prev_y: y,
            radius,
            phase: 1,
            phase_count: 1,
            phase_hp: hp,
            phase_max_hp: hp,
            invulnerable: false,
            overload: None,
            pattern: PatternId::None,
            loop_ticks: 0,
            telegraph: None,
            timeout_ticks_left: u32::MAX,
            hull: Vec::new(),
            parts: Vec::new(),
            hit_flash: 0,
            entrance_progress: 1.0,
            defeat_progress: 0.0,
        }
    }

    pub(crate) fn legacy(kind: BossKind) -> Self {
        Self::new(
            kind,
            super::PLAYFIELD_WIDTH / 2.0,
            super::PLAYFIELD_HEIGHT / 3.0,
            LEGACY_HP,
            LEGACY_RADIUS,
        )
    }

    /// v1 behaviour: hold still, cycle aimed shot / wall / spiral every 2 s.
    pub(crate) fn legacy_update(
        &mut self,
        bullets: &mut Vec<Bullet>,
        player: (f32, f32),
        events: &mut Vec<GameEvent>,
    ) {
        self.prev_x = self.x;
        self.prev_y = self.y;
        self.hit_flash = self.hit_flash.saturating_sub(1);
        self.loop_ticks += 1;
        if !self.loop_ticks.is_multiple_of(LEGACY_PATTERN_TICKS) {
            return;
        }
        let pattern = (self.loop_ticks / LEGACY_PATTERN_TICKS) % 3;
        self.pattern = [
            PatternId::WardenGateFan,
            PatternId::WardenShutterWall,
            PatternId::WardenHaloRing,
        ][pattern as usize];
        events.push(GameEvent::BossPattern {
            boss: self.kind,
            pattern: self.pattern,
        });
        let v = LEGACY_BULLET_SPEED;
        match pattern {
            0 => {
                let a = super::patterns::aim(self.x, self.y, player.0, player.1);
                let (dx, dy) = super::patterns::dir(a);
                bullets.push(Bullet::new(
                    BulletKind::Pellet,
                    self.x,
                    self.y,
                    dx * v,
                    dy * v,
                ));
            }
            1 => {
                let slot = super::PLAYFIELD_WIDTH / 10.0;
                for i in (0..10).filter(|&i| i != 5) {
                    let x = (i as f32 + 0.5) * slot;
                    bullets.push(Bullet::new(BulletKind::Orb, x, self.y, 0.0, v));
                }
            }
            _ => {
                let offset = self.loop_ticks as f32 / 120.0 * 0.6;
                for i in 0..12 {
                    let a = offset + i as f32 * std::f32::consts::TAU / 12.0;
                    let (vx, vy) = (v * a.cos(), v * a.sin());
                    bullets.push(Bullet::new(BulletKind::Pellet, self.x, self.y, vx, vy));
                }
            }
        }
    }
}
