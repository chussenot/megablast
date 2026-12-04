//! Pickups: credit chips, Megablast shards and the Power Core (§2.3, §6.2).

use super::bullets::BulletKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PickupKind {
    Chip1,
    Chip5,
    Shard,
    PowerCore,
}

impl PickupKind {
    pub fn radius(self) -> f32 {
        match self {
            PickupKind::Chip1 => 5.0,
            PickupKind::Chip5 => 7.0,
            PickupKind::Shard => 4.0,
            PickupKind::PowerCore => 10.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pickup {
    pub id: u32,
    pub kind: PickupKind,
    pub x: f32,
    pub y: f32,
    pub prev_x: f32,
    pub prev_y: f32,
    pub vx: f32,
    pub vy: f32,
    /// Credits (chips, shards) or the cannon tier (Power Core).
    pub value: u32,
    pub homing: bool,
    /// Lifetime left (Power Core); `u16::MAX` = unlimited.
    pub ticks_left: u16,
    /// Ticks alive.
    pub age: u16,
    /// The bullet a shard was cancelled from (§14.2 #4).
    pub from: Option<BulletKind>,
}

impl Pickup {
    pub fn new(id: u32, kind: PickupKind, x: f32, y: f32, vx: f32, vy: f32, value: u32) -> Self {
        Self {
            id,
            kind,
            x,
            y,
            prev_x: x,
            prev_y: y,
            vx,
            vy,
            value,
            homing: false,
            ticks_left: u16::MAX,
            age: 0,
            from: None,
        }
    }
}

use super::{damage, player, Game, GameState, PlayPhase};
use crate::events::GameEvent;

/// Engine cap (§14).
pub const MAX_PICKUPS: usize = 400;
/// Chips are lost below this y (§6.2).
pub const LOST_Y: f32 = 820.0;
/// Chip burst launch speed, fan step (n ≤ 9), gravity and terminal speed.
pub const CHIP_LAUNCH: f32 = 140.0;
pub const CHIP_FAN_STEP_DEG: f32 = 20.0;
pub const CHIP_GRAVITY: f32 = 300.0;
pub const CHIP_TERMINAL: f32 = 90.0;
/// Horizontal drift decays by this fraction per second.
// shortcut: §6.2 gives no horizontal drag, so chips lose vx at 3/s; retune with art.
const CHIP_DRAG: f32 = 3.0;
/// Magnet homing: start speed, acceleration, cap; radius by level (§6.2).
pub const MAGNET_SPEED: f32 = 240.0;
pub const MAGNET_ACCEL: f32 = 1200.0;
pub const MAGNET_MAX: f32 = 600.0;
pub const MAGNET_RADIUS: [f32; 3] = [40.0, 90.0, 160.0];
/// Shards drift at 20% of the bullet velocity for 0.3 s, then home (§4).
pub const SHARD_DRIFT: f32 = 0.2;
pub const SHARD_DRIFT_TICKS: u16 = 36;
pub const SHARD_SPEED: f32 = 700.0;
/// Vacuum homing speed (§6.2).
pub const VACUUM_SPEED: f32 = 900.0;
/// The collection line (§6.2): with the player core above it, every chip
/// on screen homes at `COLLECT_LINE_SPEED`; render draws it while chips
/// exist and the core is at y ≤ `COLLECT_LINE_SHOW_Y`.
pub const COLLECT_LINE_Y: f32 = 260.0;
pub const COLLECT_LINE_SHOW_Y: f32 = 380.0;
pub const COLLECT_LINE_SPEED: f32 = 600.0;

fn is_chip(kind: PickupKind) -> bool {
    matches!(kind, PickupKind::Chip1 | PickupKind::Chip5)
}

/// Moves `p` toward (tx, ty) at `speed`, never overshooting.
fn home(p: &mut Pickup, tx: f32, ty: f32, speed: f32, dt: f32) {
    let (dx, dy) = (tx - p.x, ty - p.y);
    let d = dx.hypot(dy).max(f32::EPSILON);
    p.homing = true;
    p.vx = speed * dx / d;
    p.vy = speed * dy / d;
    let step = (speed * dt).min(d);
    p.x += dx / d * step;
    p.y += dy / d * step;
}

impl Game {
    /// Credit chips on screen.
    pub(crate) fn has_chips(&self) -> bool {
        self.pickups.iter().any(|p| is_chip(p.kind))
    }

    /// Adds a pickup unless the engine cap is reached.
    pub(crate) fn push_pickup(&mut self, p: Pickup) {
        if self.pickups.len() < MAX_PICKUPS {
            self.pickups.push(p);
        }
    }

    /// A kill worth `value` drops `value div 5` Chip5s and `value mod 5`
    /// Chip1s in a deterministic fan (n ≤ 9) or ring (§6.2).
    pub(crate) fn drop_chips(&mut self, x: f32, y: f32, value: u32) {
        let kinds = (0..value / 5)
            .map(|_| (PickupKind::Chip5, 5))
            .chain((0..value % 5).map(|_| (PickupKind::Chip1, 1)))
            .collect::<Vec<_>>();
        let n = kinds.len();
        for (i, (kind, v)) in kinds.into_iter().enumerate() {
            let deg = if n <= 9 {
                (i as f32 - (n as f32 - 1.0) / 2.0) * CHIP_FAN_STEP_DEG
            } else {
                i as f32 * 360.0 / n as f32
            };
            let a = deg.to_radians();
            let (vx, vy) = (CHIP_LAUNCH * a.sin(), -CHIP_LAUNCH * a.cos());
            let id = self.next_id();
            self.push_pickup(Pickup::new(id, kind, x, y, vx, vy, v));
        }
    }

    /// A shard worth `value` from a cancelled bullet (§4).
    pub(crate) fn drop_shard(&mut self, b: &super::Bullet, value: u32) {
        let id = self.next_id();
        let (vx, vy) = (b.vx * SHARD_DRIFT, b.vy * SHARD_DRIFT);
        let mut p = Pickup::new(id, PickupKind::Shard, b.x, b.y, vx, vy, value);
        p.from = Some(b.kind);
        self.push_pickup(p);
    }

    /// Chips fall and get magnetised, shards drift then home, the Power
    /// Core bounces; during a vacuum everything homes at 900 px/s.
    pub(crate) fn advance_pickups(&mut self, dt: f32) {
        let vacuum = self.state == GameState::Playing(PlayPhase::BossDefeated);
        let (px, py) = (self.player.x, self.player.y);
        let magnet = MAGNET_RADIUS[(self.loadout.magnet_lv as usize).min(2)];
        let chips = self.pickups.iter().filter(|p| is_chip(p.kind)).count() as u16;
        let line = self.player.alive && py <= COLLECT_LINE_Y;
        if line && self.player.prev_y > COLLECT_LINE_Y && chips > 0 {
            self.events.push(GameEvent::CollectLineTriggered { chips });
        }
        self.collect_line_y = (chips > 0 && py <= COLLECT_LINE_SHOW_Y).then_some(COLLECT_LINE_Y);
        let mut expired = Vec::new();
        for p in &mut self.pickups {
            p.prev_x = p.x;
            p.prev_y = p.y;
            p.age = p.age.saturating_add(1);
            if vacuum {
                home(p, px, py, VACUUM_SPEED, dt);
                continue;
            }
            match p.kind {
                PickupKind::PowerCore => {
                    if !Game::advance_power_core(p, dt) {
                        expired.push((p.x, p.y));
                    }
                }
                PickupKind::Shard if p.age > SHARD_DRIFT_TICKS => home(p, px, py, SHARD_SPEED, dt),
                PickupKind::Chip1 | PickupKind::Chip5 if line => {
                    home(p, px, py, COLLECT_LINE_SPEED, dt)
                }
                PickupKind::Chip1 | PickupKind::Chip5
                    if p.homing || (p.x - px).hypot(p.y - py) <= magnet =>
                {
                    let speed = if p.homing {
                        (p.vx.hypot(p.vy) + MAGNET_ACCEL * dt).clamp(MAGNET_SPEED, MAGNET_MAX)
                    } else {
                        MAGNET_SPEED
                    };
                    home(p, px, py, speed, dt);
                }
                PickupKind::Chip1 | PickupKind::Chip5 => {
                    p.vy = (p.vy + CHIP_GRAVITY * dt).min(CHIP_TERMINAL);
                    p.vx -= p.vx * (CHIP_DRAG * dt).min(1.0);
                    p.x += p.vx * dt;
                    p.y += p.vy * dt;
                }
                PickupKind::Shard => {
                    p.x += p.vx * dt;
                    p.y += p.vy * dt;
                }
            }
        }
        self.pickups.retain(|p| p.y <= LOST_Y && p.ticks_left > 0);
        for (x, y) in expired {
            self.events.push(GameEvent::PowerCoreExpired { x, y });
        }
    }

    /// Collects pickups touching the ship; shards are always collected,
    /// even by a ship that is respawning (§4).
    pub(crate) fn collect_pickups(&mut self) {
        let alive = self.player.alive;
        let (px, py) = (self.player.x, self.player.y);
        let mut collected = 0;
        let mut cores = Vec::new();
        self.pickups.retain(|p| {
            let reach = match p.kind {
                PickupKind::PowerCore => damage::CORE_PICKUP_RADIUS,
                _ => player::PICKUP_RADIUS + p.kind.radius(),
            };
            let hit = (alive || p.kind == PickupKind::Shard) && (p.x - px).hypot(p.y - py) <= reach;
            match (hit, p.kind) {
                (true, PickupKind::PowerCore) => cores.push(*p),
                (true, _) => collected += p.value,
                _ => {}
            }
            !hit
        });
        for core in cores {
            self.recover_power_core(&core);
        }
        if collected > 0 {
            self.credits += collected;
            self.stats.credits_earned += collected;
            self.events.push(GameEvent::CreditCollected {
                value: collected,
                x: px,
                y: py,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Input;

    fn in_play() -> Game {
        let mut g = Game::with_seed(1);
        g.state = GameState::Playing(PlayPhase::Waves);
        g.scroll_speed = 0.0;
        g.player.invuln = u16::MAX;
        g
    }

    fn idle(g: &mut Game, n: u32) {
        for _ in 0..n {
            g.tick(&Input::default(), crate::FIXED_DT);
        }
    }

    #[test]
    fn chips_burst_deterministically_and_fall_out_of_reach() {
        let mut g = in_play();
        g.player.x = 40.0;
        g.drop_chips(400.0, 300.0, 13);
        let kinds: Vec<PickupKind> = g.pickups.iter().map(|p| p.kind).collect();
        assert_eq!(kinds.iter().filter(|&&k| k == PickupKind::Chip5).count(), 2);
        assert_eq!(kinds.len(), 5);
        assert!(
            (g.pickups[2].vx).abs() < 1e-3,
            "the middle chip goes straight up"
        );
        idle(&mut g, 12 * 120);
        assert!(g.pickups.is_empty(), "lost below y 820");
        assert_eq!(g.credits, 0);
    }

    #[test]
    fn the_magnet_radius_grows_with_its_level() {
        for (lv, reach) in [(0, false), (2, true)] {
            let mut g = in_play();
            g.loadout.magnet_lv = lv;
            let (x, y) = (g.player.x + 120.0, g.player.y);
            g.drop_chips(x, y, 1);
            idle(&mut g, 1);
            assert_eq!(g.pickups[0].homing, reach, "magnet Lv{lv}");
        }
    }

    #[test]
    fn crossing_the_collection_line_homes_every_chip() {
        let mut g = in_play();
        g.drop_chips(500.0, 700.0, 7);
        g.player.y = 300.0;
        idle(&mut g, 1);
        assert_eq!(g.collect_line_y, Some(COLLECT_LINE_Y), "shown at y ≤ 380");
        let up = Input {
            up: true,
            ..Input::default()
        };
        for _ in 0..30 {
            g.tick(&up, crate::FIXED_DT);
        }
        assert!(g
            .events
            .iter()
            .any(|e| matches!(e, GameEvent::CollectLineTriggered { chips: 3 })));
        assert!(g.pickups.iter().all(|p| p.homing));
        idle(&mut g, 120);
        assert_eq!((g.credits, g.collect_line_y), (7, None));
    }

    #[test]
    fn a_vacuum_leaves_no_pickups() {
        let mut g = in_play();
        for x in [20.0, 300.0, 580.0] {
            g.drop_chips(x, 100.0, 23);
        }
        g.state = GameState::Playing(PlayPhase::BossDefeated);
        idle(&mut g, 120);
        assert!(g.pickups.is_empty());
        assert_eq!(g.credits, 69);
    }
}
