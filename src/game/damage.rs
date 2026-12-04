//! Hull hits, death, respawn and the Power Core (§2.2, §2.3).

use super::player::{self, InvulnCause};
use super::{collide, weapons, BulletKind, Game, Hint, Pickup, PickupKind};
use crate::events::{CancelCause, ChainBreakCause, DroneLossCause, GameEvent, KillCause};
use crate::levels::EnemyKind;

pub const HIT_HITSTOP: u8 = 6;
pub const DEATH_HITSTOP: u8 = 18;
/// A hull hit cancels bullets this close to the core.
pub const HIT_CANCEL_RADIUS: f32 = 64.0;
/// `BulletsCancelled.positions` is capped (§14.2 #3).
const MAX_CANCEL_POSITIONS: usize = 300;
pub const CORE_SPEED: f32 = 90.0;
pub const CORE_LIFETIME: u16 = 10 * 120;
pub const CORE_PICKUP_RADIUS: f32 = 28.0;
/// Hints stay on screen 4 s (§9.7).
pub const HINT_TICKS: u32 = 4 * 120;

impl Game {
    /// Freezes the world for `ticks` (never shortens a running hitstop).
    pub(crate) fn add_hitstop(&mut self, ticks: u8) {
        if ticks > self.hitstop {
            self.hitstop = ticks;
            self.events.push(GameEvent::Hitstop { ticks });
        }
    }

    /// Cancels enemy bullets within `radius` of the core (all when
    /// `None`), with no shards.
    pub(crate) fn cancel_bullets(&mut self, radius: Option<f32>, cause: CancelCause) {
        let (px, py) = (self.player.x, self.player.y);
        let mut positions = Vec::new();
        let mut count = 0u16;
        self.enemy_bullets.retain(|b| {
            let near = radius.is_none_or(|r| (b.x - px).hypot(b.y - py) <= r);
            if near {
                count += 1;
                if positions.len() < MAX_CANCEL_POSITIONS {
                    positions.push((b.x, b.y, b.kind));
                }
            }
            !near
        });
        if count > 0 {
            self.events.push(GameEvent::BulletsCancelled {
                count,
                cause,
                credits: 0,
                positions,
            });
        }
    }

    pub(crate) fn break_chain(&mut self, cause: ChainBreakCause) {
        let count = self.chain.count;
        if count > 0 {
            self.events.push(GameEvent::ChainBroken { count, cause });
        }
        self.chain.count = 0;
        self.chain.multiplier = 1;
        self.chain.timer = 0;
    }

    /// One hull segment off, unless the ship is invulnerable (§2.2).
    pub(crate) fn hit_player(&mut self) {
        if !self.player.vulnerable() {
            return;
        }
        self.stats.hull_hits += 1;
        if self.player.hit(&mut self.events) {
            self.stats.deaths += 1;
            return self.kill_player();
        }
        self.add_hitstop(HIT_HITSTOP);
        self.cancel_bullets(Some(HIT_CANCEL_RADIUS), CancelCause::PlayerHit);
        self.break_chain(ChainBreakCause::Hit);
        self.megablast.meter *= 0.5;
    }

    fn kill_player(&mut self) {
        let (x, y) = (self.player.x, self.player.y);
        self.add_hitstop(DEATH_HITSTOP);
        self.cancel_bullets(None, CancelCause::Death);
        self.break_chain(ChainBreakCause::Death);
        for (i, d) in self.drones.drain(..).enumerate() {
            self.events.push(GameEvent::DroneLost {
                idx: i as u8,
                x: d.x,
                y: d.y,
                cause: DroneLossCause::PlayerDied,
            });
        }
        self.loadout.drones_owned = 0;
        let tier = self.loadout.cannon_tier;
        weapons::downgrade(&mut self.loadout);
        self.deaths += 1;
        if tier >= 2 {
            self.drop_power_core(x, y, tier);
        }
        self.megablast.meter = 0.0;
        self.megablast.stocks = 1;
        self.megablast.full = self.megablast.stocks >= self.megablast.capacity;
        self.lives = self.lives.saturating_sub(1);
        self.events.push(GameEvent::PlayerDied {
            x,
            y,
            lives_left: self.lives,
        });
        if self.lives == 0 {
            self.game_over();
        }
    }

    /// Counts down a dead ship to its fly-in (§2.2 steps 7–9).
    pub(crate) fn tick_respawn(&mut self) {
        let p = &mut self.player;
        if p.alive || self.lives == 0 {
            return;
        }
        p.respawn_ticks = p.respawn_ticks.saturating_sub(1);
        if p.respawn_ticks > 0 {
            return;
        }
        p.hull = p.max_hull;
        p.start_fly_in(player::INVULN_ON_RESPAWN, InvulnCause::Respawn);
        let (x, y) = (p.x, p.y);
        self.events.push(GameEvent::PlayerRespawned { x, y });
    }

    /// Bodies touching the core: one hull segment; a Mote or Skiff dies
    /// on contact for nothing; Bastions are on the ground (§2.2).
    pub(crate) fn resolve_contact(&mut self) {
        let (px, py) = (self.player.x, self.player.y);
        if !self.player.alive {
            return;
        }
        let r = player::CORE_RADIUS;
        let mut touched = false;
        let mut i = 0;
        while i < self.enemies.len() {
            let e = &self.enemies[i];
            if e.kind == EnemyKind::Bastion
                || !collide::circle_circle(e.x, e.y, e.radius, px, py, r)
            {
                i += 1;
                continue;
            }
            touched = true;
            if matches!(e.kind, EnemyKind::Mote | EnemyKind::Skiff) {
                let e = self.enemies.remove(i);
                self.events.push(GameEvent::EnemyDied {
                    id: e.id,
                    kind: e.kind,
                    x: e.x,
                    y: e.y,
                    credit_value: 0,
                    score: 0,
                    cause: KillCause::Contact,
                    facing: e.facing,
                });
            } else {
                i += 1;
            }
        }
        touched |= self.boss.as_ref().is_some_and(|b| {
            collide::circle_circle(b.x, b.y, b.radius, px, py, r)
                || b.parts
                    .iter()
                    .any(|p| p.alive && collide::circle_circle(p.x, p.y, p.radius, px, py, r))
                || b.hull
                    .iter()
                    .any(|c| collide::circle_capsule(px, py, r, c.ax, c.ay, c.bx, c.by, c.r))
        });
        touched |= self.beam_touches_player();
        if touched {
            self.hit_player();
        }
    }

    /// Per bullet (§14 step 12): drone absorb, then player core hit. Both
    /// are off while the ship is invulnerable: bullets pass through (§2.2).
    pub(crate) fn resolve_bullet_hits(&mut self) {
        if !self.player.vulnerable() {
            return;
        }
        let (px, py) = (self.player.x, self.player.y);
        let r = player::CORE_RADIUS;
        let mut i = 0;
        while i < self.enemy_bullets.len() {
            let b = self.enemy_bullets[i];
            let shield = self.drones.iter().position(|d| {
                d.shielding
                    && collide::circle_circle(
                        b.x,
                        b.y,
                        b.radius,
                        d.x,
                        d.y,
                        weapons::DRONE_SHIELD_RADIUS,
                    )
            });
            if let Some(d) = shield {
                self.enemy_bullets.remove(i);
                self.absorb(d, b.kind);
                continue;
            }
            if collide::circle_circle(b.x, b.y, b.radius, px, py, r) {
                self.enemy_bullets.remove(i);
                self.hit_player();
                return;
            }
            if self.state.is_playing() {
                self.try_graze(i);
            }
            i += 1;
        }
    }

    /// A focus-formation drone eats a bullet (§2.4).
    fn absorb(&mut self, idx: usize, kind: BulletKind) {
        let d = &mut self.drones[idx];
        let cost = if kind == BulletKind::Heavy { 2 } else { 1 };
        d.integrity = d.integrity.saturating_sub(cost);
        d.since_absorb = 0;
        d.hit_flash = 4;
        let (integrity_left, x, y) = (d.integrity, d.x, d.y);
        // Counts as a graze for charge and the chain, without score (§2.4).
        self.add_charge(super::scoring::GRAZE_CHARGE);
        self.chain_refresh();
        let d = &mut self.drones[idx];
        self.events.push(GameEvent::DroneHit {
            idx: idx as u8,
            integrity_left,
        });
        if integrity_left == 0 {
            d.wrecked = true;
            d.shielding = false;
            self.events.push(GameEvent::DroneLost {
                idx: idx as u8,
                x,
                y,
                cause: DroneLossCause::Destroyed,
            });
        }
    }

    /// Wrecked drones are rebuilt free at the SectorIntro (§2.4).
    pub(crate) fn rebuild_drones(&mut self) {
        for (i, d) in self.drones.iter_mut().enumerate() {
            if d.wrecked {
                *d = weapons::Drone::new(d.x, d.y);
                self.events.push(GameEvent::DroneRebuilt { idx: i as u8 });
            }
        }
    }

    /// The lost tier as a Power Core; one at a time (§2.3).
    fn drop_power_core(&mut self, x: f32, y: f32, tier: u8) {
        if let Some(i) = self
            .pickups
            .iter()
            .position(|p| p.kind == PickupKind::PowerCore)
        {
            let old = self.pickups.remove(i);
            self.events
                .push(GameEvent::PowerCoreExpired { x: old.x, y: old.y });
        }
        let (x, y) = (x.clamp(40.0, 560.0), y.clamp(140.0, 600.0));
        let side = if self.deaths % 2 == 1 { -1.0 } else { 1.0 };
        let v = CORE_SPEED / std::f32::consts::SQRT_2;
        let id = self.next_id();
        let mut core = Pickup::new(id, PickupKind::PowerCore, x, y, side * v, -v, tier as u32);
        core.ticks_left = CORE_LIFETIME;
        self.pickups.push(core);
        self.events.push(GameEvent::PowerCoreDropped { x, y, tier });
        self.show_hint(Hint::PowerCore);
    }

    /// Shows `hint` once per run, never in attract (§9.7).
    pub(crate) fn show_hint(&mut self, hint: Hint) {
        let bit = 1u8 << hint as u8;
        if self.attract || self.hints_shown & bit != 0 {
            return;
        }
        self.hints_shown |= bit;
        self.hint = Some((hint, HINT_TICKS));
        self.events.push(GameEvent::HintShown { hint });
    }

    /// Bounces a Power Core inside its box and expires it (§2.3).
    pub(crate) fn advance_power_core(p: &mut Pickup, dt: f32) -> bool {
        p.x += p.vx * dt;
        p.y += p.vy * dt;
        if !(20.0..=580.0).contains(&p.x) {
            p.vx = -p.vx;
            p.x = p.x.clamp(20.0, 580.0);
        }
        if !(120.0..=700.0).contains(&p.y) {
            p.vy = -p.vy;
            p.y = p.y.clamp(120.0, 700.0);
        }
        p.ticks_left = p.ticks_left.saturating_sub(1);
        p.ticks_left > 0
    }

    /// Picks up a Power Core within 28 px: +1 tier, never above the tier
    /// it dropped from.
    pub(crate) fn recover_power_core(&mut self, p: &Pickup) {
        let tier = (self.loadout.cannon_tier + 1).min(p.value as u8);
        self.loadout.cannon_tier = tier.max(self.loadout.cannon_tier);
        self.events.push(GameEvent::PowerCoreRecovered {
            tier: self.loadout.cannon_tier,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Bullet, BulletKind, GameState, Input, PlayPhase};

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

    fn bullet_on_core(g: &mut Game) {
        let (x, y) = (g.player.x, g.player.y);
        g.enemy_bullets
            .push(Bullet::new(BulletKind::Pellet, x, y, 0.0, 0.0));
    }

    fn count(g: &Game, f: fn(&GameEvent) -> bool) -> usize {
        g.events.iter().filter(|e| f(e)).count()
    }

    #[test]
    fn max_hull_hits_kill_and_bullets_pass_through_invulnerability() {
        let mut g = in_play();
        bullet_on_core(&mut g);
        idle(&mut g, 1);
        assert_eq!(g.player.hull, player::MAX_HULL - 1);
        assert_eq!(g.hitstop, HIT_HITSTOP);
        // Invulnerable: a bullet on the core passes through and survives.
        idle(&mut g, 10);
        bullet_on_core(&mut g);
        idle(&mut g, 1);
        assert_eq!(g.player.hull, player::MAX_HULL - 1);
        assert_eq!(g.enemy_bullets.len(), 1, "passed through");
        g.enemy_bullets.clear();
        for _ in 1..player::MAX_HULL {
            g.player.invuln = 0;
            g.hitstop = 0;
            bullet_on_core(&mut g);
            idle(&mut g, 1);
        }
        assert!(!g.player.alive);
        assert_eq!(g.lives, 2);
        assert_eq!(count(&g, |e| matches!(e, GameEvent::PlayerDied { .. })), 1);
        // Respawn: hitstop, 1 s, then the fly-in with a full hull.
        idle(&mut g, DEATH_HITSTOP as u32 + player::RESPAWN_DELAY as u32);
        assert!(g.player.alive && g.player.fly_in);
        assert_eq!(g.player.hull, player::MAX_HULL);
        assert_eq!(g.player.invuln_cause, Some(InvulnCause::Respawn));
    }

    #[test]
    fn core_recovery_restores_one_tier_and_one_core_at_a_time() {
        let mut g = in_play();
        g.loadout.cannon_tier = 4;
        g.player.hull = 1;
        g.hit_player();
        assert_eq!(g.loadout.cannon_tier, 3);
        assert!(matches!(g.hint, Some((Hint::PowerCore, _))));
        let cores = |g: &Game| {
            g.pickups
                .iter()
                .filter(|p| p.kind == PickupKind::PowerCore)
                .count()
        };
        assert_eq!(cores(&g), 1);
        // A second death while the core is out replaces it.
        idle(&mut g, 200);
        g.player.invuln = 0;
        g.player.hull = 1;
        g.hit_player();
        assert_eq!(g.loadout.cannon_tier, 2);
        assert_eq!(cores(&g), 1);
        assert_eq!(g.pickups[0].value, 3);
        // Fly the core onto the ship: +1 tier, capped at the dropped tier.
        idle(&mut g, 400);
        let core = g.pickups[0];
        g.player.x = core.x;
        g.player.y = core.y;
        idle(&mut g, 1);
        assert_eq!(cores(&g), 0);
        assert_eq!(g.loadout.cannon_tier, 3);
    }

    #[test]
    fn a_core_expires_after_10_s() {
        let mut g = in_play();
        g.loadout.cannon_tier = 2;
        g.player.hull = 1;
        g.hit_player();
        g.player.respawn_ticks = u16::MAX; // keep the ship off the core
        idle(&mut g, CORE_LIFETIME as u32 + DEATH_HITSTOP as u32 + 1);
        assert!(g.pickups.iter().all(|p| p.kind != PickupKind::PowerCore));
        assert!(g
            .events
            .iter()
            .any(|e| matches!(e, GameEvent::PowerCoreExpired { .. })));
    }

    #[test]
    fn a_mote_dies_on_contact_for_nothing_and_a_bastion_never_touches() {
        let mut g = in_play();
        let (x, y) = (g.player.x, g.player.y);
        let id = g.next_id();
        g.enemies.push(crate::game::enemies::spawn(
            id,
            EnemyKind::Bastion,
            x,
            y,
            x,
            y,
        ));
        g.resolve_contact();
        assert_eq!(g.player.hull, player::MAX_HULL);
        let id = g.next_id();
        g.enemies
            .push(crate::game::enemies::spawn(id, EnemyKind::Mote, x, y, x, y));
        let score = g.score;
        g.resolve_contact();
        assert_eq!(g.player.hull, player::MAX_HULL - 1);
        assert_eq!(g.enemies.len(), 1);
        assert_eq!(g.score, score);
    }
}
