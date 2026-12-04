//! Regular enemies (§7). Legacy v1 movement until the roster refactor
//! (§15 step 7); the per-kind stats are final.

use super::bullets::{Bullet, BulletKind};
use super::telegraph::Telegraph;
use crate::events::GameEvent;
use crate::levels::EnemyKind;

/// Per-kind data (§7.1, sector 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KindStats {
    pub radius: f32,
    pub hp: f32,
    pub score: u32,
    pub credits: u32,
    pub charge: f32,
}

pub fn stats(kind: EnemyKind) -> KindStats {
    let s = |radius, hp, score, credits, charge| KindStats {
        radius,
        hp,
        score,
        credits,
        charge,
    };
    match kind {
        EnemyKind::Mote => s(10.0, 8.0, 100, 3, 8.0),
        EnemyKind::Skiff => s(11.0, 20.0, 300, 6, 12.0),
        EnemyKind::Lancer => s(12.0, 24.0, 400, 8, 20.0),
        EnemyKind::Riser => s(12.0, 30.0, 400, 10, 20.0),
        EnemyKind::Loom => s(15.0, 80.0, 600, 15, 30.0),
        EnemyKind::Bastion => s(16.0, 100.0, 700, 15, 30.0),
        EnemyKind::Bulwark => s(30.0, 900.0, 5000, 80, 150.0),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Enemy {
    pub id: u32,
    pub kind: EnemyKind,
    pub x: f32,
    pub y: f32,
    pub prev_x: f32,
    pub prev_y: f32,
    pub radius: f32,
    pub hp: f32,
    pub max_hp: f32,
    pub hit_flash: u8,
    /// Radians: Bastion barrel, Lancer nose (0 = up).
    pub facing: f32,
    /// Fully inside the playfield.
    pub on_screen: bool,
    pub telegraph: Option<Telegraph>,
    /// Ticks since spawn (§14.2 #6).
    pub age: u32,
    pub(crate) entered: bool,
    // Legacy v1 movement state.
    t: f32,
    anchor_x: f32,
    anchor_y: f32,
    phase: f32,
}

const POPCORN_FALL_SPEED: f32 = 60.0;
const POPCORN_DRIFT_AMPLITUDE: f32 = 40.0;
const POPCORN_DRIFT_FREQUENCY: f32 = 2.0;
const DIVER_SPEED: f32 = 220.0;
const TURRET_FIRE_INTERVAL: f32 = 0.7;
const TURRET_BULLET_SPEED: f32 = 180.0;
const WEAVER_AMPLITUDE_X: f32 = 90.0;
const WEAVER_AMPLITUDE_Y: f32 = 40.0;
const WEAVER_FREQUENCY: f32 = 1.5;
const WEAVER_FIRE_INTERVAL: f32 = 0.5;
const WEAVER_BULLET_SPEED: f32 = 150.0;
const FALL_SPEED: f32 = 90.0;

pub fn spawn(id: u32, kind: EnemyKind, x: f32, y: f32, player_x: f32, player_y: f32) -> Enemy {
    let st = stats(kind);
    Enemy {
        id,
        kind,
        x,
        y,
        prev_x: x,
        prev_y: y,
        radius: st.radius,
        hp: st.hp,
        max_hp: st.hp,
        hit_flash: 0,
        facing: std::f32::consts::PI,
        on_screen: false,
        telegraph: None,
        age: 0,
        entered: false,
        t: 0.0,
        anchor_x: player_x,
        anchor_y: player_y,
        phase: 0.0,
    }
}

/// Fully inside the playfield.
pub fn fully_on_screen(x: f32, y: f32, r: f32) -> bool {
    x - r >= 0.0
        && x + r <= super::PLAYFIELD_WIDTH
        && y - r >= 0.0
        && y + r <= super::PLAYFIELD_HEIGHT
}

/// Moves and fires every enemy (legacy v1 behaviour).
pub fn update(
    enemies: &mut [Enemy],
    bullets: &mut Vec<Bullet>,
    scroll_dy: f32,
    (player_x, player_y): (f32, f32),
    fire_frozen: bool,
    dt: f32,
    events: &mut Vec<GameEvent>,
) {
    for e in enemies.iter_mut() {
        e.prev_x = e.x;
        e.prev_y = e.y;
        e.age += 1;
        e.hit_flash = e.hit_flash.saturating_sub(1);
        let before = e.t;
        match e.kind {
            EnemyKind::Mote => {
                if e.t <= 0.0 {
                    e.phase = e.x;
                }
                e.t += dt;
                e.y += POPCORN_FALL_SPEED * dt;
                e.x = e.phase + POPCORN_DRIFT_AMPLITUDE * (e.t * POPCORN_DRIFT_FREQUENCY).sin();
            }
            EnemyKind::Lancer => {
                if e.t <= 0.0 {
                    e.phase = (e.anchor_y - e.y).atan2(e.anchor_x - e.x);
                    e.facing = e.phase + std::f32::consts::FRAC_PI_2;
                }
                e.t += dt;
                e.x += DIVER_SPEED * dt * e.phase.cos();
                e.y += DIVER_SPEED * dt * e.phase.sin();
            }
            EnemyKind::Bastion => {
                e.t += dt;
                e.y += scroll_dy;
                e.facing = (player_x - e.x).atan2(e.y - player_y);
                if !fire_frozen && crosses(before, e.t, TURRET_FIRE_INTERVAL) {
                    let b = aimed(e.x, e.y, player_x, player_y, TURRET_BULLET_SPEED);
                    fire(e, bullets, vec![b], events);
                }
            }
            EnemyKind::Loom => {
                if e.t <= 0.0 {
                    e.anchor_x = e.x;
                    e.anchor_y = e.y;
                }
                e.t += dt;
                e.phase += dt * WEAVER_FREQUENCY;
                e.x = e.anchor_x + WEAVER_AMPLITUDE_X * e.phase.sin();
                e.y = e.anchor_y + WEAVER_AMPLITUDE_Y * (2.0 * e.phase).sin();
                if !fire_frozen && crosses(before, e.t, WEAVER_FIRE_INTERVAL) {
                    let b = Bullet::new(BulletKind::Pellet, e.x, e.y, 0.0, WEAVER_BULLET_SPEED);
                    fire(e, bullets, vec![b], events);
                }
            }
            EnemyKind::Skiff | EnemyKind::Riser | EnemyKind::Bulwark => {
                e.t += dt;
                e.y += FALL_SPEED * dt;
            }
        }
        e.on_screen = fully_on_screen(e.x, e.y, e.radius);
        e.entered |= e.on_screen;
    }
}

fn fire(e: &Enemy, bullets: &mut Vec<Bullet>, new: Vec<Bullet>, events: &mut Vec<GameEvent>) {
    let Some(first) = new.first() else { return };
    events.push(GameEvent::EnemyFired {
        id: e.id,
        kind: e.kind,
        x: e.x,
        y: e.y,
        bullets: new.len() as u16,
        bullet: first.kind,
    });
    bullets.extend(new);
}

fn crosses(before: f32, after: f32, interval: f32) -> bool {
    (before / interval).floor() < (after / interval).floor()
}

/// A Pellet from (x, y) toward (tx, ty).
pub fn aimed(x: f32, y: f32, tx: f32, ty: f32, speed: f32) -> Bullet {
    let (dx, dy) = (tx - x, ty - y);
    let len = dx.hypot(dy).max(f32::EPSILON);
    Bullet::new(BulletKind::Pellet, x, y, speed * dx / len, speed * dy / len)
}

pub fn advance_bullets(bullets: &mut [Bullet], dt: f32) {
    for b in bullets.iter_mut() {
        b.x += b.vx * dt;
        b.y += b.vy * dt;
        b.age = b.age.saturating_add(1);
    }
}
