//! The player ship (§2). Legacy v1 HP model until §15 step 3.

use crate::events::GameEvent;

pub const PLAYER_RADIUS: f32 = 12.0;
pub const MAX_HP: f32 = 100.0;
pub const SPEED: f32 = 260.0;
pub const CORE_RADIUS: f32 = 3.0;
pub const MAX_HULL: u8 = 3;
const INVULN_ON_HIT: u16 = 180;
const INVULN_ON_RESPAWN: u16 = 240;
pub const SPAWN_X: f32 = 300.0;
pub const SPAWN_Y: f32 = 700.0;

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
    /// Legacy v1 HP (removed in step 3).
    pub hp: f32,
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
            hp: MAX_HP,
        }
    }

    fn sync_hull(&mut self) {
        let seg = MAX_HP / MAX_HULL as f32;
        self.hull = ((self.hp / seg).ceil().max(0.0) as u8).min(self.max_hull);
    }

    /// Restores one hull segment (shop Repair).
    pub fn repair(&mut self) {
        self.hp = (self.hp + MAX_HP / MAX_HULL as f32).min(MAX_HP);
        self.sync_hull();
    }

    pub fn update(&mut self, input: &super::Input, dt: f32) {
        self.prev_x = self.x;
        self.prev_y = self.y;
        let dx = input.right as i32 - input.left as i32;
        let dy = input.down as i32 - input.up as i32;
        if dx != 0 || dy != 0 {
            let len = ((dx * dx + dy * dy) as f32).sqrt();
            self.x += dx as f32 / len * SPEED * dt;
            self.y += dy as f32 / len * SPEED * dt;
        }
        self.bank_ticks += (dx as i8 * 10 - self.bank_ticks).signum();
        self.x = self
            .x
            .clamp(PLAYER_RADIUS, super::PLAYFIELD_WIDTH - PLAYER_RADIUS);
        self.y = self
            .y
            .clamp(PLAYER_RADIUS, super::PLAYFIELD_HEIGHT - PLAYER_RADIUS);
        self.invuln = self.invuln.saturating_sub(1);
        if self.invuln == 0 {
            self.invuln_cause = None;
        }
    }

    /// Applies `dmg` unless invulnerable. Returns true when a life is
    /// spent; the caller decides about respawning.
    pub fn hit(&mut self, dmg: f32, events: &mut Vec<GameEvent>) -> bool {
        if self.invuln > 0 {
            return false;
        }
        self.invuln = INVULN_ON_HIT;
        self.invuln_cause = Some(InvulnCause::Hit);
        self.hp -= dmg;
        self.sync_hull();
        events.push(GameEvent::PlayerHit {
            x: self.x,
            y: self.y,
            hull_left: self.hull,
        });
        self.hp <= 0.0
    }

    /// Resets to the spawn point with full HP and respawn invulnerability.
    pub fn respawn(&mut self) {
        let spawn = Self::new();
        self.x = spawn.x;
        self.y = spawn.y;
        self.prev_x = spawn.x;
        self.prev_y = spawn.y;
        self.hp = MAX_HP;
        self.sync_hull();
        self.invuln = INVULN_ON_RESPAWN;
        self.invuln_cause = Some(InvulnCause::Respawn);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Input;

    #[test]
    fn diagonal_movement_does_not_exceed_speed() {
        let mut p = Player::new();
        let start = (p.x, p.y);
        let input = Input {
            up: true,
            right: true,
            ..Default::default()
        };
        p.update(&input, 0.1);
        let dist = (p.x - start.0).hypot(p.y - start.1);
        assert!(dist <= SPEED * 0.1 + 1e-4);
    }

    #[test]
    fn hit_is_noop_while_invulnerable() {
        let mut p = Player::new();
        p.invuln = 10;
        let mut events = Vec::new();
        assert!(!p.hit(50.0, &mut events));
        assert_eq!(p.hp, MAX_HP);
        assert!(events.is_empty());
    }
}
