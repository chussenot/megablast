//! Player weapons (§3) and drones (§2.4). Legacy v1 firing until §15
//! step 4.

use crate::events::GameEvent;

pub const PROJECTILE_SPEED: f32 = 520.0;
pub const CANNON_DAMAGE: f32 = 10.0;
pub const SHOT_RADIUS: f32 = 4.0;
const FIRE_INTERVAL: f32 = 1.0 / 6.0;
const DRONE_FIRE_INTERVAL: f32 = 0.5;
const DRONE_DAMAGE: f32 = 10.0;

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
    pub(crate) fire_cooldown: f32,
    pub(crate) drone_cooldown: f32,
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
            fire_cooldown: 0.0,
            drone_cooldown: 0.0,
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
}

pub const DRONE_INTEGRITY: u8 = 4;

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
        }
    }
}

/// Legacy v1 volley: cannon fan by tier, side shots with wing guns, a
/// rear shot with the tail gun, drones on their own cadence.
pub fn update(
    loadout: &mut Loadout,
    shots: &mut Vec<Shot>,
    origin_x: f32,
    origin_y: f32,
    fire_held: bool,
    dt: f32,
    events: &mut Vec<GameEvent>,
) {
    loadout.fire_cooldown = (loadout.fire_cooldown - dt).max(0.0);
    loadout.drone_cooldown = (loadout.drone_cooldown - dt).max(0.0);
    let (x, y) = (origin_x, origin_y);
    while fire_held && loadout.fire_cooldown <= 0.0 {
        loadout.fire_cooldown += FIRE_INTERVAL;
        shots.push(Shot::new(
            Weapon::Cannon,
            x,
            y,
            0.0,
            -PROJECTILE_SPEED,
            CANNON_DAMAGE,
        ));
        for &deg in extra_cannon_angles(loadout.cannon_tier) {
            let a = f32::to_radians(deg);
            let (vx, vy) = (PROJECTILE_SPEED * a.sin(), -PROJECTILE_SPEED * a.cos());
            shots.push(Shot::new(Weapon::Cannon, x, y, vx, vy, CANNON_DAMAGE));
        }
        events.push(GameEvent::ShotFired {
            weapon: Weapon::Cannon,
            x,
            y,
        });
        if loadout.wing_lv > 0 {
            for vx in [-PROJECTILE_SPEED, PROJECTILE_SPEED] {
                shots.push(Shot::new(Weapon::Wing, x, y, vx, 0.0, CANNON_DAMAGE));
            }
            events.push(GameEvent::ShotFired {
                weapon: Weapon::Wing,
                x,
                y,
            });
        }
        if loadout.tail_lv > 0 {
            shots.push(Shot::new(
                Weapon::Tail,
                x,
                y,
                0.0,
                PROJECTILE_SPEED,
                CANNON_DAMAGE,
            ));
            events.push(GameEvent::ShotFired {
                weapon: Weapon::Tail,
                x,
                y,
            });
        }
    }
    while loadout.drones_owned > 0 && loadout.drone_cooldown <= 0.0 {
        loadout.drone_cooldown += DRONE_FIRE_INTERVAL;
        for _ in 0..loadout.drones_owned {
            shots.push(Shot::new(
                Weapon::Drone,
                x,
                y,
                0.0,
                -PROJECTILE_SPEED,
                DRONE_DAMAGE,
            ));
        }
        events.push(GameEvent::ShotFired {
            weapon: Weapon::Drone,
            x,
            y,
        });
    }
}

fn extra_cannon_angles(tier: u8) -> &'static [f32] {
    match tier {
        2 => &[10.0],
        3 => &[-18.0, 18.0],
        4 => &[-30.0, -15.0, 15.0, 30.0],
        _ => &[],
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
