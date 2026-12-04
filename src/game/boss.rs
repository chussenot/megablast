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
    /// Ticks since the current phase started (break included).
    pub(crate) t: u32,
    /// Ticks of fighting (WARNING excluded), for `BossDefeated.time_s`.
    pub(crate) fight_ticks: u32,
    /// Aims locked at a telegraph's start (§8 rule 3).
    pub(crate) aim: f32,
    pub(crate) stream_aim: f32,
    /// Where the phase-start blend starts (§10 Movement).
    pub(crate) from: (f32, f32),
    /// Timed out: leaving upward with no bounty (§10).
    pub(crate) retreating: bool,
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
            t: 0,
            fight_ticks: 0,
            aim: 0.0,
            stream_aim: 0.0,
            from: (x, y),
            retreating: false,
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

// ---------------------------------------------------------------------
// Shared boss rules (§10): parts, phase breaks, timeout, defeat.
// ---------------------------------------------------------------------

use super::{Game, GameState, PlayPhase};
use crate::events::CancelCause;

/// A phase break: 10-tick hitstop, full cancel, 2.0 s invulnerable.
pub const PHASE_BREAK_TICKS: u32 = 240;
pub const PHASE_BREAK_HITSTOP: u8 = 10;
/// A destroyed part: 5,000 × multiplier, +5 chain, +200 charge by shots.
pub const PART_SCORE: u32 = 5000;
pub const PART_CHARGE: f32 = 200.0;
/// Phase-start blend to the movement formula (§10 Movement).
pub const BLEND_TICKS: u32 = 120;

/// Credits a destroyed part drops (§6.3: a Warden pod is worth 40).
pub fn part_credits(kind: PartKind) -> u32 {
    match kind {
        PartKind::SentinelWing => 25,
        PartKind::WardenPod => 40,
        PartKind::CrucibleArm => 60,
        PartKind::MegalithPylon | PartKind::MegalithCannon => 80,
    }
}

/// Defeat score, not multiplied (§11).
pub fn defeat_score(kind: BossKind) -> u32 {
    match kind {
        BossKind::Sentinel => 20_000,
        BossKind::SentinelMk2 => 30_000,
        BossKind::Warden => 50_000,
        BossKind::Crucible => 80_000,
        BossKind::Megalith => 150_000,
    }
}

/// Defeat hitstop (§10).
pub fn defeat_hitstop(kind: BossKind) -> u8 {
    match kind {
        BossKind::Sentinel | BossKind::SentinelMk2 => 12,
        BossKind::Warden => 24,
        BossKind::Crucible => 30,
        BossKind::Megalith => 36,
    }
}

fn smoothstep(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

impl Boss {
    /// Moves toward `target` with the phase-start blend.
    pub(crate) fn blend_to(&mut self, target: (f32, f32)) {
        let k = smoothstep(self.t as f32 / BLEND_TICKS as f32);
        self.x = self.from.0 + (target.0 - self.from.0) * k;
        self.y = self.from.1 + (target.1 - self.from.1) * k;
    }

    /// Ages the core and part telegraphs by one tick.
    pub(crate) fn age_telegraphs(&mut self) {
        let age = |t: &mut Option<Telegraph>| {
            if let Some(tg) = t {
                tg.ticks += 1;
                if tg.ticks >= tg.duration {
                    *t = None;
                }
            }
        };
        age(&mut self.telegraph);
        for p in &mut self.parts {
            age(&mut p.telegraph);
        }
    }
}

impl Game {
    /// Step 17 (before the defeat check): destroyed parts, phase breaks
    /// and the timeout.
    pub(crate) fn tick_boss_rules(&mut self) {
        let fighting = matches!(
            self.state,
            GameState::Playing(PlayPhase::MidBoss | PlayPhase::Boss)
        );
        let Some(boss) = &mut self.boss else { return };
        if !fighting {
            return;
        }
        let kind = boss.kind;
        let mut dead = Vec::new();
        for p in boss.parts.iter_mut().filter(|p| p.alive && p.hp <= 0.0) {
            p.alive = false;
            p.hp = 0.0;
            p.telegraph = None;
            dead.push((p.id, p.kind, p.x, p.y));
        }
        let mut phase_break = None;
        if boss.phase_hp <= 0.0 && boss.phase < boss.phase_count {
            boss.phase += 1;
            boss.phase_hp = boss.phase_max_hp_for(boss.phase);
            boss.phase_max_hp = boss.phase_hp;
            boss.invulnerable = true;
            boss.t = 0;
            boss.from = (boss.x, boss.y);
            boss.telegraph = None;
            phase_break = Some(boss.phase);
        }
        let timed_out = boss.timeout_ticks_left == 0 && boss.phase_hp > 0.0;
        let by_shots = self.megablast.shockwave.is_none();
        for (part, pk, x, y) in dead {
            self.events.push(GameEvent::BossPartDestroyed {
                boss: kind,
                part,
                x,
                y,
            });
            self.add_score_mult(PART_SCORE);
            self.chain_add(5);
            if by_shots {
                self.add_charge(PART_CHARGE);
            }
            self.drop_chips(x, y, part_credits(pk));
        }
        if let Some(phase) = phase_break {
            self.add_hitstop(PHASE_BREAK_HITSTOP);
            self.auto_cancel(CancelCause::PhaseBreak);
            self.chain_add(10);
            self.events
                .push(GameEvent::BossPhaseChanged { boss: kind, phase });
        }
        if timed_out {
            if let Some(b) = &mut self.boss {
                b.retreating = true;
                b.invulnerable = true;
                b.telegraph = None;
            }
            self.events.push(GameEvent::BossTimeout { boss: kind });
            let cause = if kind.is_midboss() {
                CancelCause::MidBossDefeat
            } else {
                CancelCause::BossDefeat
            };
            self.auto_cancel(cause);
            self.set_state(GameState::Playing(PlayPhase::BossDefeated));
        }
    }
}

impl Boss {
    /// Max HP of phase `n` (1-based).
    pub(crate) fn phase_max_hp_for(&self, n: u8) -> f32 {
        match self.kind {
            BossKind::Warden => super::warden::PHASE_HP[(n as usize - 1).min(1)],
            _ => self.phase_max_hp,
        }
    }
}
