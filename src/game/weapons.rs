//! Player weapons (§3): the main cannon tier table, wing and tail guns,
//! the focus rule, and the positioned drones with their shield (§2.4).

use crate::events::GameEvent;

/// All player shots have this collision radius (§3).
pub const SHOT_RADIUS: f32 = 4.0;
/// Forward damage multiplier in focus (§3).
pub const FOCUS_DAMAGE_MUL: f32 = 1.10;

pub const CANNON_SPEED: f32 = 900.0;
/// Kept for consumers that predate the tier table: the cannon shot speed.
pub const PROJECTILE_SPEED: f32 = CANNON_SPEED;
/// 12 volleys/s.
pub const CANNON_INTERVAL: u16 = 10;
/// Kept for consumers: the T1 centre-pair damage per shot.
pub const CANNON_DAMAGE: f32 = 5.0;

/// One cannon pair: normal x offset, normal angle (deg), focus x offset,
/// damage per shot at tiers 1–4 (0 = not fitted at that tier). §3.1.
struct CannonPair {
    x: f32,
    angle: f32,
    focus_x: f32,
    damage: [f32; 4],
}

const CANNON_PAIRS: [CannonPair; 4] = [
    CannonPair {
        x: 6.0,
        angle: 0.0,
        focus_x: 4.0,
        damage: [5.0, 6.0, 7.0, 8.0],
    },
    CannonPair {
        x: 10.0,
        angle: 2.0,
        focus_x: 6.0,
        damage: [0.0, 3.0, 4.0, 5.0],
    },
    CannonPair {
        x: 12.0,
        angle: 10.0,
        focus_x: 8.0,
        damage: [0.0, 0.0, 3.0, 4.0],
    },
    CannonPair {
        x: 14.0,
        angle: 22.0,
        focus_x: 10.0,
        damage: [0.0, 0.0, 0.0, 3.0],
    },
];

pub const WING_SPEED: f32 = 800.0;
pub const WING_INTERVAL: u16 = 12;
pub const WING_DAMAGE: f32 = 4.0;
/// Wing guns per side, by level: (normal x, normal y, angle deg, focus x,
/// focus y). §3.2.
const WING_GUNS: [(f32, f32, f32, f32, f32); 2] =
    [(14.0, 2.0, 80.0, 18.0, -4.0), (12.0, -2.0, 60.0, 22.0, 0.0)];

pub const TAIL_SPEED: f32 = 800.0;
pub const TAIL_INTERVAL: u16 = 12;
/// Tail shots per side: (x, angle off 180° in deg, damage), by level. §3.3.
const TAIL_LV1: [(f32, f32, f32); 1] = [(5.0, 0.0, 4.0)];
const TAIL_LV2: [(f32, f32, f32); 2] = [(5.0, 0.0, 6.0), (8.0, 20.0, 4.0)];

pub const DRONE_SPEED: f32 = 900.0;
pub const DRONE_INTERVAL: u16 = 15;
pub const DRONE_DAMAGE: f32 = 5.0;
pub const DRONE_INTEGRITY: u8 = 4;
/// Shield hitbox in the focus formation (§2.4).
pub const DRONE_SHIELD_RADIUS: f32 = 8.0;
/// +1 integrity after this long without an absorb.
pub const DRONE_REGEN_TICKS: u16 = 600;
/// Follow rate: `pos += (slot − pos) · min(1, 20·dt)`.
const DRONE_FOLLOW: f32 = 20.0;
const DRONE_SLOTS_NORMAL: [(f32, f32); 2] = [(-28.0, 6.0), (28.0, 6.0)];
const DRONE_SLOTS_FOCUS: [(f32, f32); 2] = [(-9.0, -18.0), (9.0, -18.0)];
const DRONE_SLOT_FOCUS_SINGLE: (f32, f32) = (0.0, -20.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Weapon {
    Cannon,
    Wing,
    Tail,
    Drone,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Loadout {
    /// 1..=4.
    pub cannon_tier: u8,
    pub wing_lv: u8,
    pub tail_lv: u8,
    pub magnet_lv: u8,
    pub capacitor_lv: u8,
    pub drones_owned: u8,
    /// Ticks until each weapon may fire again.
    pub(crate) cannon_cd: u16,
    pub(crate) wing_cd: u16,
    pub(crate) tail_cd: u16,
    pub(crate) drone_cd: u16,
}

impl Default for Loadout {
    fn default() -> Self {
        Self {
            cannon_tier: 1,
            wing_lv: 0,
            tail_lv: 0,
            magnet_lv: 0,
            capacitor_lv: 0,
            drones_owned: 0,
            cannon_cd: 0,
            wing_cd: 0,
            tail_cd: 0,
            drone_cd: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shot {
    pub weapon: Weapon,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub radius: f32,
    /// Fired in focus mode.
    pub focus: bool,
    pub damage: f32,
}

impl Shot {
    pub fn new(weapon: Weapon, x: f32, y: f32, vx: f32, vy: f32, damage: f32) -> Self {
        Self {
            weapon,
            x,
            y,
            vx,
            vy,
            radius: SHOT_RADIUS,
            focus: false,
            damage,
        }
    }

    /// A shot from (x, y) at `deg` degrees from straight up (clockwise).
    fn angled(weapon: Weapon, (x, y): (f32, f32), deg: f32, speed: f32, damage: f32) -> Self {
        let a = deg.to_radians();
        Self::new(weapon, x, y, speed * a.sin(), -speed * a.cos(), damage)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drone {
    pub x: f32,
    pub y: f32,
    pub prev_x: f32,
    pub prev_y: f32,
    pub integrity: u8,
    pub max_integrity: u8,
    pub wrecked: bool,
    /// In the focus (shield) formation.
    pub shielding: bool,
    pub hit_flash: u8,
    /// Ticks since the last absorb (regeneration).
    pub(crate) since_absorb: u16,
}

impl Drone {
    pub fn new(x: f32, y: f32) -> Self {
        Self {
            x,
            y,
            prev_x: x,
            prev_y: y,
            integrity: DRONE_INTEGRITY,
            max_integrity: DRONE_INTEGRITY,
            wrecked: false,
            shielding: false,
            hit_flash: 0,
            since_absorb: 0,
        }
    }
}

/// The slot of drone `i` of `n` relative to the player core.
pub fn drone_slot(i: usize, n: usize, focus: bool) -> (f32, f32) {
    match (focus, n) {
        (true, 1) => DRONE_SLOT_FOCUS_SINGLE,
        (true, _) => DRONE_SLOTS_FOCUS[i.min(1)],
        (false, _) => DRONE_SLOTS_NORMAL[i.min(1)],
    }
}

/// Drones follow their slots with a visible lag and regenerate (§2.4).
pub fn update_drones(drones: &mut [Drone], px: f32, py: f32, focus: bool, dt: f32) {
    let n = drones.len();
    let k = (DRONE_FOLLOW * dt).min(1.0);
    for (i, d) in drones.iter_mut().enumerate() {
        d.prev_x = d.x;
        d.prev_y = d.y;
        d.hit_flash = d.hit_flash.saturating_sub(1);
        let (sx, sy) = drone_slot(i, n, focus);
        d.x += (px + sx - d.x) * k;
        d.y += (py + sy - d.y) * k;
        d.shielding = focus && !d.wrecked;
        if d.wrecked || d.integrity >= d.max_integrity {
            d.since_absorb = 0;
            continue;
        }
        d.since_absorb += 1;
        if d.since_absorb >= DRONE_REGEN_TICKS {
            d.since_absorb = 0;
            d.integrity += 1;
        }
    }
}

/// Fires every weapon whose timer is ready while `fire_held` (§3).
pub fn update(
    loadout: &mut Loadout,
    drones: &[Drone],
    shots: &mut Vec<Shot>,
    (x, y): (f32, f32),
    focus: bool,
    fire_held: bool,
    events: &mut Vec<GameEvent>,
) {
    for cd in [
        &mut loadout.cannon_cd,
        &mut loadout.wing_cd,
        &mut loadout.tail_cd,
        &mut loadout.drone_cd,
    ] {
        *cd = cd.saturating_sub(1);
    }
    if !fire_held {
        return;
    }
    let start = shots.len();
    let fwd = if focus { FOCUS_DAMAGE_MUL } else { 1.0 };
    let mut fired = |weapon| events.push(GameEvent::ShotFired { weapon, x, y });
    if loadout.cannon_cd == 0 {
        loadout.cannon_cd = CANNON_INTERVAL;
        let tier = (loadout.cannon_tier.clamp(1, 4) - 1) as usize;
        for pair in CANNON_PAIRS.iter().filter(|p| p.damage[tier] > 0.0) {
            let (ox, deg) = if focus {
                (pair.focus_x, 0.0)
            } else {
                (pair.x, pair.angle)
            };
            for side in [-1.0, 1.0] {
                let at = (x + side * ox, y);
                let dmg = pair.damage[tier] * fwd;
                shots.push(Shot::angled(
                    Weapon::Cannon,
                    at,
                    side * deg,
                    CANNON_SPEED,
                    dmg,
                ));
            }
        }
        fired(Weapon::Cannon);
    }
    if loadout.wing_lv > 0 && loadout.wing_cd == 0 {
        loadout.wing_cd = WING_INTERVAL;
        for &(nx, ny, deg, fx, fy) in WING_GUNS.iter().take(loadout.wing_lv as usize) {
            for side in [-1.0, 1.0] {
                shots.push(if focus {
                    let at = (x + side * fx, y + fy);
                    Shot::angled(Weapon::Wing, at, 0.0, WING_SPEED, WING_DAMAGE * fwd)
                } else {
                    let at = (x + side * nx, y + ny);
                    Shot::angled(Weapon::Wing, at, side * deg, WING_SPEED, WING_DAMAGE)
                });
            }
        }
        fired(Weapon::Wing);
    }
    if loadout.tail_lv > 0 && loadout.tail_cd == 0 {
        loadout.tail_cd = TAIL_INTERVAL;
        let guns: &[(f32, f32, f32)] = if loadout.tail_lv >= 2 {
            &TAIL_LV2
        } else {
            &TAIL_LV1
        };
        for &(ox, off, dmg) in guns {
            for side in [-1.0, 1.0] {
                let deg = 180.0 - side * off;
                shots.push(Shot::angled(
                    Weapon::Tail,
                    (x + side * ox, y),
                    deg,
                    TAIL_SPEED,
                    dmg,
                ));
            }
        }
        fired(Weapon::Tail);
    }
    if loadout.drone_cd == 0 && drones.iter().any(|d| !d.wrecked) {
        loadout.drone_cd = DRONE_INTERVAL;
        for d in drones.iter().filter(|d| !d.wrecked) {
            let dmg = DRONE_DAMAGE * fwd;
            shots.push(Shot::angled(
                Weapon::Drone,
                (d.x, d.y),
                0.0,
                DRONE_SPEED,
                dmg,
            ));
        }
        fired(Weapon::Drone);
    }
    for s in &mut shots[start..] {
        s.focus = focus;
    }
}

pub fn advance_shots(shots: &mut [Shot], dt: f32) {
    for s in shots.iter_mut() {
        s.x += s.vx * dt;
        s.y += s.vy * dt;
    }
}

pub fn downgrade(loadout: &mut Loadout) {
    loadout.cannon_tier = loadout.cannon_tier.saturating_sub(1).max(1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{enemies, Bullet, BulletKind, Game, GameState, Input, PlayPhase};
    use crate::levels::EnemyKind;

    /// A Playing game with `loadout`, the ship at (300, 700), invulnerable.
    fn armed(loadout: Loadout) -> Game {
        let mut g = Game::with_seed(1);
        g.state = GameState::Playing(PlayPhase::Waves);
        g.scroll_speed = 0.0;
        g.loadout = loadout;
        g.sync_loadout();
        g.player.invuln = u16::MAX;
        g
    }

    /// Damage per second on a fixed dummy of radius `r` at (x, y), over
    /// 1,200 ticks after the stream has settled (§3.5).
    fn dps(loadout: Loadout, focus: bool, r: f32, (x, y): (f32, f32)) -> f32 {
        let mut g = armed(loadout);
        let mut dummy = enemies::spawn(1, EnemyKind::Bastion, x, y, 0.0, 0.0);
        dummy.radius = r;
        g.enemies.push(dummy);
        let input = Input {
            fire: true,
            focus,
            ..Input::default()
        };
        let mut dealt = 0.0;
        for t in 0..240 + 1200 {
            let e = &mut g.enemies[0];
            (e.x, e.y, e.hp) = (x, y, 1e4);
            g.enemy_bullets.clear();
            g.tick(&input, crate::FIXED_DT);
            if t >= 240 {
                dealt += 1e4 - g.enemies[0].hp;
            }
        }
        dealt / 10.0
    }

    fn lo(cannon_tier: u8, wing_lv: u8, tail_lv: u8, drones_owned: u8) -> Loadout {
        Loadout {
            cannon_tier,
            wing_lv,
            tail_lv,
            drones_owned,
            ..Loadout::default()
        }
    }

    const SMALL: (f32, f32) = (300.0, 300.0);
    const BOSS: (f32, f32) = (300.0, 250.0);

    fn close(got: f32, want: f32) {
        assert!((got - want).abs() <= want * 0.01, "got {got}, want {want}");
    }

    #[test]
    fn dps_table_matches_3_5_on_the_dummies() {
        let small = [120.0, 144.0, 168.0, 192.0];
        let boss = [120.0, 216.0, 264.0, 312.0];
        let focus = [132.0, 238.0, 370.0, 528.0];
        for t in 1..=4u8 {
            let i = t as usize - 1;
            close(dps(lo(t, 0, 0, 0), false, 10.0, SMALL), small[i]);
            close(dps(lo(t, 0, 0, 0), false, 26.0, BOSS), boss[i]);
            close(dps(lo(t, 0, 0, 0), true, 10.0, SMALL), focus[i]);
        }
        // Wing focus +88 / +176, drones +40 normal / +44 focus.
        close(dps(lo(1, 1, 0, 0), true, 26.0, BOSS), 132.0 + 88.0);
        close(dps(lo(1, 2, 0, 0), true, 26.0, BOSS), 132.0 + 176.0);
        close(dps(lo(1, 0, 0, 1), false, 26.0, BOSS), 160.0);
        close(dps(lo(1, 0, 0, 1), true, 10.0, SMALL), 176.0);
        // Average at S3 and maxed, on the boss collider.
        close(dps(lo(3, 1, 1, 1), false, 26.0, BOSS), 304.0);
        close(dps(lo(3, 1, 1, 1), true, 26.0, BOSS), 502.0);
        close(dps(lo(4, 2, 2, 2), false, 26.0, BOSS), 392.0);
        close(dps(lo(4, 2, 2, 2), true, 26.0, BOSS), 792.0);
        // Side and rear.
        let a = 80f32.to_radians();
        let side = (314.0 + 227.0 * a.sin(), 702.0 - 227.0 * a.cos());
        close(dps(lo(1, 1, 0, 0), false, 11.0, side), 40.0);
        close(dps(lo(1, 0, 1, 0), false, 10.0, (300.0, 780.0)), 80.0);
        close(dps(lo(1, 0, 2, 0), false, 10.0, (300.0, 780.0)), 120.0);
    }

    #[test]
    fn drones_fire_only_while_fire_is_held() {
        let mut g = armed(lo(1, 0, 0, 2));
        for _ in 0..120 {
            g.tick(&Input::default(), crate::FIXED_DT);
        }
        assert!(g.player_shots.is_empty());
    }

    fn shielded(focus: bool) -> (Game, Input) {
        let mut g = armed(lo(1, 0, 0, 1));
        g.player.invuln = 0;
        let input = Input {
            focus,
            ..Input::default()
        };
        for _ in 0..120 {
            g.tick(&input, crate::FIXED_DT);
        }
        (g, input)
    }

    fn bullet_on_drone(g: &mut Game) {
        let d = g.drones[0];
        g.enemy_bullets
            .push(Bullet::new(BulletKind::Pellet, d.x, d.y, 0.0, 0.0));
    }

    #[test]
    fn drones_absorb_only_in_focus_and_never_while_invulnerable() {
        let (mut g, input) = shielded(false);
        bullet_on_drone(&mut g);
        g.tick(&input, crate::FIXED_DT);
        assert_eq!(g.drones[0].integrity, DRONE_INTEGRITY, "normal: intangible");
        let (mut g, input) = shielded(true);
        g.player.invuln = 60;
        bullet_on_drone(&mut g);
        g.tick(&input, crate::FIXED_DT);
        assert_eq!(g.drones[0].integrity, DRONE_INTEGRITY, "invulnerable");
        assert_eq!(g.enemy_bullets.len(), 1, "passed through");
        g.player.invuln = 0;
        g.tick(&input, crate::FIXED_DT);
        assert_eq!(g.drones[0].integrity, DRONE_INTEGRITY - 1);
        assert!(g.enemy_bullets.is_empty());
        assert_eq!(g.player.hull, g.player.max_hull);
    }

    #[test]
    fn wrecked_drones_return_at_the_sector_intro_and_regenerate() {
        let (mut g, input) = shielded(true);
        for _ in 0..DRONE_INTEGRITY {
            bullet_on_drone(&mut g);
            g.tick(&input, crate::FIXED_DT);
        }
        assert!(g.drones[0].wrecked);
        assert!(g.events.iter().any(|e| matches!(
            e,
            GameEvent::DroneLost {
                cause: crate::events::DroneLossCause::Destroyed,
                ..
            }
        )));
        g.start_sector(2);
        assert!(!g.drones[0].wrecked);
        assert_eq!(g.drones[0].integrity, DRONE_INTEGRITY);
        assert!(g
            .events
            .iter()
            .any(|e| matches!(e, GameEvent::DroneRebuilt { idx: 0 })));
        // Regeneration: +1 after 5 s without an absorb.
        let (mut g, input) = shielded(true);
        bullet_on_drone(&mut g);
        g.tick(&input, crate::FIXED_DT);
        for _ in 0..DRONE_REGEN_TICKS {
            g.tick(&input, crate::FIXED_DT);
        }
        assert_eq!(g.drones[0].integrity, DRONE_INTEGRITY);
    }

    #[test]
    fn drones_are_lost_on_death() {
        let mut g = armed(lo(1, 0, 0, 2));
        g.player.invuln = 0;
        g.player.hull = 1;
        g.hit_player();
        assert!(g.drones.is_empty());
        assert_eq!(g.loadout.drones_owned, 0);
    }
}
