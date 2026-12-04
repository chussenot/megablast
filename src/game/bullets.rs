//! Enemy bullets and beams (§8).

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BulletKind {
    Pellet,
    Needle,
    Orb,
    Heavy,
}

impl BulletKind {
    /// Hit radius (§8).
    pub fn radius(self) -> f32 {
        match self {
            BulletKind::Pellet => 3.0,
            BulletKind::Needle => 2.0,
            BulletKind::Orb => 5.0,
            BulletKind::Heavy => 9.0,
        }
    }
}

/// A Heavy bursts after this many ticks (1.0 s, §10.3) ...
pub const HEAVY_FUSE_TICKS: u16 = 120;
/// ... or when within this distance of the player core ...
pub const HEAVY_BURST_DISTANCE: f32 = 160.0;
/// ... into a ring of this many Pellets at this speed.
pub const HEAVY_BURST_COUNT: u8 = 8;
pub const HEAVY_BURST_SPEED: f32 = 180.0;
/// Engine cap on beams (§14).
pub const MAX_BEAMS: usize = 8;
/// Ticks a beam takes to fade after its active window.
pub const BEAM_FADE_TICKS: u16 = 12;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bullet {
    pub kind: BulletKind,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub radius: f32,
    /// Already counted as a graze.
    pub grazed: bool,
    /// Ticks alive.
    pub age: u16,
    /// Vertical acceleration (px/s²) up to `vy_max` (Slag Pour, §10.3).
    pub(crate) ay: f32,
    pub(crate) vy_max: f32,
}

impl Bullet {
    pub fn new(kind: BulletKind, x: f32, y: f32, vx: f32, vy: f32) -> Self {
        Self {
            kind,
            x,
            y,
            vx,
            vy,
            radius: kind.radius(),
            grazed: false,
            age: 0,
            ay: 0.0,
            vy_max: 0.0,
        }
    }

    /// One tick of motion.
    pub fn advance(&mut self, dt: f32) {
        if self.ay != 0.0 {
            self.vy = (self.vy + self.ay * dt).min(self.vy_max);
        }
        self.x += self.vx * dt;
        self.y += self.vy * dt;
        self.age = self.age.saturating_add(1);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BeamKind {
    /// A capsule from (x0, y0) along `angle`.
    Line,
    /// A full-height vertical band of `width` centred on x0.
    Pillar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BeamState {
    Telegraph,
    Active,
    Fading,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beam {
    pub id: u32,
    pub kind: BeamKind,
    pub x0: f32,
    pub y0: f32,
    /// Radians, 0 = up, positive = clockwise.
    pub angle: f32,
    pub length: f32,
    pub width: f32,
    pub state: BeamState,
    /// Ticks elapsed in `state`, of `duration`.
    pub ticks: u16,
    pub duration: u16,
    /// Previous tick's geometry (§14.2 #5).
    pub prev_x0: f32,
    pub prev_y0: f32,
    pub prev_angle: f32,
}

use super::patterns::{BeamDef, Emitter};
use super::{collide, player, Game};
use crate::events::GameEvent;

impl Game {
    /// Starts a beam's telegraph; `None` at the 8-beam cap.
    #[cfg_attr(not(test), allow(dead_code))] // shortcut: bosses call it from step 12b
    pub(crate) fn start_beam(
        &mut self,
        def: &BeamDef,
        x0: f32,
        y0: f32,
        angle: f32,
    ) -> Option<u32> {
        if self.beams.len() >= MAX_BEAMS {
            return None;
        }
        let id = self.next_id();
        let (kind, length) = if def.pillar {
            (BeamKind::Pillar, super::PLAYFIELD_HEIGHT)
        } else {
            (BeamKind::Line, 1000.0)
        };
        self.beams.push(Beam {
            id,
            kind,
            x0,
            y0,
            angle,
            length,
            width: def.width,
            state: BeamState::Telegraph,
            ticks: 0,
            duration: def.telegraph,
            prev_x0: x0,
            prev_y0: y0,
            prev_angle: angle,
        });
        self.beam_active.push((id, def.active));
        Some(id)
    }

    /// Beam state machine: Telegraph → Active → Fading → gone.
    pub(crate) fn tick_beams(&mut self) {
        let mut i = 0;
        while i < self.beams.len() {
            let b = &mut self.beams[i];
            b.prev_x0 = b.x0;
            b.prev_y0 = b.y0;
            b.prev_angle = b.angle;
            b.ticks += 1;
            if b.ticks < b.duration {
                i += 1;
                continue;
            }
            let (id, x, w) = (b.id, b.x0, b.width);
            match b.state {
                BeamState::Telegraph => {
                    let active = self
                        .beam_active
                        .iter()
                        .find(|(bid, _)| *bid == id)
                        .map_or(1, |(_, a)| *a);
                    let b = &mut self.beams[i];
                    b.state = BeamState::Active;
                    b.ticks = 0;
                    b.duration = active;
                    let kind = b.kind;
                    self.events.push(GameEvent::BeamStarted { id, kind, x, w });
                }
                BeamState::Active => {
                    b.state = BeamState::Fading;
                    b.ticks = 0;
                    b.duration = BEAM_FADE_TICKS;
                    self.events.push(GameEvent::BeamEnded { id });
                }
                BeamState::Fading => {
                    self.beams.remove(i);
                    self.beam_active.retain(|(bid, _)| *bid != id);
                    continue;
                }
            }
            i += 1;
        }
    }

    /// An active beam or pillar touching the player core.
    pub(crate) fn beam_touches_player(&self) -> bool {
        let (px, py, r) = (self.player.x, self.player.y, player::CORE_RADIUS);
        self.beams
            .iter()
            .filter(|b| b.state == BeamState::Active)
            .any(|b| match b.kind {
                BeamKind::Pillar => (px - b.x0).abs() <= b.width / 2.0 + r,
                BeamKind::Line => {
                    let (dx, dy) = super::patterns::dir(b.angle);
                    let (bx, by) = (b.x0 + dx * b.length, b.y0 + dy * b.length);
                    collide::circle_capsule(px, py, r, b.x0, b.y0, bx, by, b.width / 2.0)
                }
            })
    }

    /// Heavies burst into a Pellet ring after their fuse or near the core
    /// (§10.3).
    pub(crate) fn tick_heavies(&mut self) {
        let (px, py) = (self.player.x, self.player.y);
        let mut bursts = Vec::new();
        self.enemy_bullets.retain(|b| {
            let go = b.kind == BulletKind::Heavy
                && (b.age >= HEAVY_FUSE_TICKS || (b.x - px).hypot(b.y - py) < HEAVY_BURST_DISTANCE);
            if go {
                bursts.push((b.x, b.y));
            }
            !go
        });
        for (x, y) in bursts {
            let mut em = Emitter {
                bullets: &mut self.enemy_bullets,
                telemetry: &mut self.telemetry,
                player: (px, py),
            };
            let count = em.ring(
                BulletKind::Pellet,
                x,
                y,
                0.0,
                HEAVY_BURST_COUNT,
                HEAVY_BURST_SPEED,
            );
            self.events.push(GameEvent::BulletBurst { x, y, count });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::patterns::defs;
    use crate::game::{Capsule, GameState, Input, PlayPhase};

    fn in_play() -> Game {
        let mut g = Game::with_seed(1);
        g.state = GameState::Playing(PlayPhase::Waves);
        g.scroll_speed = 0.0;
        g
    }

    fn idle(g: &mut Game, n: u32) {
        for _ in 0..n {
            g.tick(&Input::default(), crate::FIXED_DT);
        }
    }

    #[test]
    fn a_pillar_hits_only_while_active_and_ends_with_events() {
        let mut g = in_play();
        let def = defs::MEGALITH_MERIDIAN;
        g.start_beam(&def, g.player.x + 100.0, 0.0, 0.0);
        idle(&mut g, def.telegraph as u32 - 1);
        assert_eq!(g.player.hull, player::MAX_HULL, "telegraphs never hit");
        idle(&mut g, 1);
        assert!(g
            .events
            .iter()
            .any(|e| matches!(e, GameEvent::BeamStarted { .. })));
        idle(&mut g, 1);
        assert_eq!(g.player.hull, player::MAX_HULL - 1);
        idle(&mut g, def.active as u32 + BEAM_FADE_TICKS as u32 + 6);
        assert!(g.beams.is_empty());
        assert!(g
            .events
            .iter()
            .any(|e| matches!(e, GameEvent::BeamEnded { .. })));
    }

    #[test]
    fn a_heavy_bursts_into_a_pellet_ring_after_its_fuse() {
        let mut g = in_play();
        g.enemy_bullets
            .push(Bullet::new(BulletKind::Heavy, 300.0, 100.0, 0.0, 0.0));
        idle(&mut g, HEAVY_FUSE_TICKS as u32 - 1);
        assert_eq!(g.enemy_bullets.len(), 1);
        idle(&mut g, 1);
        assert_eq!(g.enemy_bullets.len(), HEAVY_BURST_COUNT as usize);
        assert!(g
            .events
            .iter()
            .any(|e| matches!(e, GameEvent::BulletBurst { count: 8, .. })));
        // Close to the core it bursts at once.
        let mut g = in_play();
        let (x, y) = (g.player.x, g.player.y - 150.0);
        g.enemy_bullets
            .push(Bullet::new(BulletKind::Heavy, x, y, 0.0, 0.0));
        idle(&mut g, 1);
        assert!(g.enemy_bullets.iter().all(|b| b.kind == BulletKind::Pellet));
    }

    #[test]
    fn boss_hull_capsules_are_contact_lethal() {
        let mut g = in_play();
        let mut boss = crate::game::warden::new_warden();
        boss.x = 100.0;
        let (px, py) = (g.player.x, g.player.y);
        boss.hull.push(Capsule {
            ax: px - 60.0,
            ay: py,
            bx: px + 60.0,
            by: py,
            r: 8.0,
        });
        g.boss = Some(boss);
        g.resolve_contact();
        assert_eq!(g.player.hull, player::MAX_HULL - 1);
    }
}
