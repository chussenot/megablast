//! The player ship (§2): movement, focus, the 3 px core, hull,
//! invulnerability and the fly-in.

use crate::events::GameEvent;

/// Half the ship's visual size; the hitbox is `CORE_RADIUS`.
pub const PLAYER_RADIUS: f32 = 12.0;
pub const SPEED: f32 = 300.0;
pub const FOCUS_SPEED: f32 = 140.0;
pub const CORE_RADIUS: f32 = 3.0;
/// Chips are collected within this distance of the core (§2.1).
pub const PICKUP_RADIUS: f32 = 22.0;
pub const MAX_HULL: u8 = 4;
/// Ticks without a hit before the hull starts to regenerate.
pub const REGEN_DELAY: u16 = 600;
/// Ticks per regenerated hull segment once regeneration has started.
pub const REGEN_INTERVAL: u16 = 180;
/// Bounds of the player core (§2.1); the top 96 px is the spawn lane.
pub const MIN_X: f32 = 16.0;
pub const MAX_X: f32 = 584.0;
pub const MIN_Y: f32 = 96.0;
pub const MAX_Y: f32 = 776.0;
pub const SPAWN_X: f32 = 300.0;
pub const SPAWN_Y: f32 = 700.0;
/// The fly-in starts here, below the field.
pub const FLY_IN_Y: f32 = 820.0;
pub const FLY_IN_TICKS: u16 = 90;
pub const INVULN_ON_HIT: u16 = 120;
/// Counted from the start of the respawn fly-in.
pub const INVULN_ON_RESPAWN: u16 = 360;
/// Death → fly-in delay.
pub const RESPAWN_DELAY: u16 = 120;

/// Why the player is invulnerable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InvulnCause {
    Hit,
    Respawn,
    Megablast,
    Intro,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Player {
    pub x: f32,
    pub y: f32,
    pub prev_x: f32,
    pub prev_y: f32,
    pub alive: bool,
    pub focus: bool,
    pub firing: bool,
    pub fly_in: bool,
    pub hull: u8,
    pub max_hull: u8,
    /// Invulnerability ticks left.
    pub invuln: u16,
    pub invuln_cause: Option<InvulnCause>,
    /// Ticks until the respawn fly-in starts (0 when alive).
    pub respawn_ticks: u16,
    pub core_radius: f32,
    /// −10..10, steps toward the held horizontal direction (§14.2 #11).
    pub bank_ticks: i8,
    /// Ticks into the fly-in.
    fly_ticks: u16,
    /// Ticks until the next regenerated hull segment.
    regen_ticks: u16,
}

impl Default for Player {
    fn default() -> Self {
        Self::new()
    }
}

impl Player {
    pub fn new() -> Self {
        Self {
            x: SPAWN_X,
            y: SPAWN_Y,
            prev_x: SPAWN_X,
            prev_y: SPAWN_Y,
            alive: true,
            focus: false,
            firing: false,
            fly_in: false,
            hull: MAX_HULL,
            max_hull: MAX_HULL,
            invuln: 0,
            invuln_cause: None,
            respawn_ticks: 0,
            core_radius: CORE_RADIUS,
            bank_ticks: 0,
            fly_ticks: 0,
            regen_ticks: 0,
        }
    }

    /// Restores one hull segment (shop Repair).
    pub fn repair(&mut self) {
        self.hull = (self.hull + 1).min(self.max_hull);
    }

    /// Starts the fly-in from below the field with `invuln` ticks of
    /// `cause` invulnerability (§2.2: one rule for intro and respawn).
    pub fn start_fly_in(&mut self, invuln: u16, cause: InvulnCause) {
        self.alive = true;
        self.fly_in = true;
        self.fly_ticks = 0;
        self.x = SPAWN_X;
        self.y = FLY_IN_Y;
        self.prev_x = self.x;
        self.prev_y = self.y;
        self.invuln = invuln;
        self.invuln_cause = Some(cause);
    }

    /// Movement, focus, fly-in and invulnerability for one tick.
    pub fn update(&mut self, input: &super::Input, dt: f32, events: &mut Vec<GameEvent>) {
        self.prev_x = self.x;
        self.prev_y = self.y;
        self.invuln = self.invuln.saturating_sub(1);
        if self.invuln == 0 {
            self.invuln_cause = None;
        }
        if !self.alive {
            return;
        }
        if input.focus != self.focus {
            self.focus = input.focus;
            events.push(GameEvent::FocusChanged { on: input.focus });
        }
        let dx = input.right as i32 - input.left as i32;
        if self.fly_in {
            self.fly_ticks += 1;
            let t = self.fly_ticks as f32 / FLY_IN_TICKS as f32;
            let ease = 1.0 - (1.0 - t).powi(2);
            self.y = FLY_IN_Y + (SPAWN_Y - FLY_IN_Y) * ease;
            self.fly_in = self.fly_ticks < FLY_IN_TICKS;
            self.bank_ticks -= self.bank_ticks.signum();
            return;
        }
        self.regenerate();
        let dy = input.down as i32 - input.up as i32;
        if dx != 0 || dy != 0 {
            let speed = if self.focus { FOCUS_SPEED } else { SPEED };
            let len = ((dx * dx + dy * dy) as f32).sqrt();
            self.x += dx as f32 / len * speed * dt;
            self.y += dy as f32 / len * speed * dt;
        }
        self.bank_ticks += (dx as i8 * 10 - self.bank_ticks).signum();
        self.x = self.x.clamp(MIN_X, MAX_X);
        self.y = self.y.clamp(MIN_Y, MAX_Y);
    }

    /// Restores one hull segment every `REGEN_INTERVAL` ticks once the
    /// ship has gone `REGEN_DELAY` ticks without a hit.
    fn regenerate(&mut self) {
        if self.hull >= self.max_hull {
            self.regen_ticks = REGEN_DELAY;
            return;
        }
        self.regen_ticks = self.regen_ticks.saturating_sub(1);
        if self.regen_ticks == 0 {
            self.hull += 1;
            self.regen_ticks = REGEN_INTERVAL;
        }
    }

    /// Can be hit: alive and not invulnerable.
    pub fn vulnerable(&self) -> bool {
        self.alive && self.invuln == 0
    }

    /// Removes one hull segment unless invulnerable. Returns true when
    /// that was the last one; the caller handles the death.
    pub fn hit(&mut self, events: &mut Vec<GameEvent>) -> bool {
        if !self.vulnerable() {
            return false;
        }
        self.hull = self.hull.saturating_sub(1);
        self.regen_ticks = REGEN_DELAY;
        events.push(GameEvent::PlayerHit {
            x: self.x,
            y: self.y,
            hull_left: self.hull,
        });
        if self.hull == 0 {
            self.alive = false;
            self.focus = false;
            self.respawn_ticks = RESPAWN_DELAY;
            return true;
        }
        self.invuln = INVULN_ON_HIT;
        self.invuln_cause = Some(InvulnCause::Hit);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Input;

    #[test]
    fn diagonal_movement_does_not_exceed_speed_and_focus_is_slower() {
        let mut p = Player::new();
        let start = (p.x, p.y);
        let mut input = Input {
            up: true,
            right: true,
            ..Default::default()
        };
        p.update(&input, 0.1, &mut Vec::new());
        let dist = (p.x - start.0).hypot(p.y - start.1);
        assert!((dist - SPEED * 0.1).abs() < 1e-3);
        input.focus = true;
        let start = (p.x, p.y);
        p.update(&input, 0.1, &mut Vec::new());
        let dist = (p.x - start.0).hypot(p.y - start.1);
        assert!((dist - FOCUS_SPEED * 0.1).abs() < 1e-3);
    }

    #[test]
    fn the_core_is_clamped_below_the_spawn_lane() {
        let mut p = Player::new();
        let up = Input {
            up: true,
            left: true,
            ..Default::default()
        };
        for _ in 0..600 {
            p.update(&up, crate::FIXED_DT, &mut Vec::new());
        }
        assert_eq!((p.x, p.y), (MIN_X, MIN_Y));
    }

    #[test]
    fn max_hull_hits_kill_and_invulnerability_blocks_hits() {
        let mut p = Player::new();
        let mut events = Vec::new();
        assert!(!p.hit(&mut events));
        assert!(!p.hit(&mut events), "invulnerable after a hit");
        assert_eq!(p.hull, MAX_HULL - 1);
        for _ in 2..MAX_HULL {
            p.invuln = 0;
            assert!(!p.hit(&mut events));
        }
        p.invuln = 0;
        assert!(p.hit(&mut events));
        assert!(!p.alive);
    }

    #[test]
    fn hull_regenerates_after_a_quiet_spell_and_a_hit_resets_it() {
        let mut p = Player::new();
        let idle = Input::default();
        let tick = |p: &mut Player, n: u16| {
            for _ in 0..n {
                p.update(&idle, crate::FIXED_DT, &mut Vec::new());
            }
        };
        p.hit(&mut Vec::new());
        p.invuln = 0;
        p.hit(&mut Vec::new());
        assert_eq!(p.hull, MAX_HULL - 2);
        tick(&mut p, REGEN_DELAY - 1);
        assert_eq!(p.hull, MAX_HULL - 2, "nothing before the delay");
        tick(&mut p, 1);
        assert_eq!(p.hull, MAX_HULL - 1);
        // A hit restarts the delay.
        p.invuln = 0;
        p.hit(&mut Vec::new());
        tick(&mut p, REGEN_DELAY);
        assert_eq!(p.hull, MAX_HULL - 1);
        tick(&mut p, REGEN_INTERVAL);
        assert_eq!(p.hull, MAX_HULL);
        tick(&mut p, 10 * REGEN_INTERVAL);
        assert_eq!(p.hull, MAX_HULL, "never above max");
    }

    #[test]
    fn fly_in_ignores_movement_and_ends_at_the_spawn() {
        let mut p = Player::new();
        p.start_fly_in(INVULN_ON_RESPAWN, InvulnCause::Respawn);
        let left = Input {
            left: true,
            ..Default::default()
        };
        for _ in 0..FLY_IN_TICKS {
            p.update(&left, crate::FIXED_DT, &mut Vec::new());
        }
        assert!(!p.fly_in);
        assert_eq!((p.x, p.y), (SPAWN_X, SPAWN_Y));
        assert!(p.invuln > 0);
    }
}
