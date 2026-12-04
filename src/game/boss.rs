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
    /// Megalith: the Overload has run (§10.4).
    pub(crate) overload_done: bool,
    /// Megalith: phase ticks since the Overload ended (intervals ×1.5).
    pub(crate) since_overload: Option<u32>,
}

use crate::events::GameEvent;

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
            overload_done: false,
            since_overload: None,
        }
    }

    /// The boss `kind` above the field, ready for its WARNING + entrance.
    pub fn spawn(kind: BossKind) -> Self {
        match kind {
            BossKind::Sentinel | BossKind::SentinelMk2 => super::sentinel::new_sentinel(kind),
            BossKind::Warden => super::warden::new_warden(),
            BossKind::Crucible => super::crucible::new_crucible(),
            BossKind::Megalith => super::megalith::new_megalith(),
        }
    }

    /// Parts of `kind` at `offsets` from the core, all alive with `hp`.
    pub(crate) fn with_parts(
        mut self,
        kind: PartKind,
        offsets: &[(f32, f32)],
        r: f32,
        hp: f32,
    ) -> Self {
        let base = self.parts.len() as u8;
        for (i, &(dx, dy)) in offsets.iter().enumerate() {
            let (x, y) = (self.x + dx, self.y + dy);
            self.parts.push(Part {
                id: base + i as u8,
                kind,
                x,
                y,
                prev_x: x,
                prev_y: y,
                radius: r,
                hp,
                max_hp: hp,
                alive: true,
                hit_flash: 0,
                telegraph: None,
            });
        }
        self
    }

    /// Moves every part to the core + its offset (in part order).
    pub(crate) fn place_parts(&mut self, offsets: &[(f32, f32)]) {
        let (x, y) = (self.x, self.y);
        for (p, &(dx, dy)) in self.parts.iter_mut().zip(offsets) {
            p.prev_x = p.x;
            p.prev_y = p.y;
            p.x = x + dx;
            p.y = y + dy;
            p.hit_flash = p.hit_flash.saturating_sub(1);
        }
    }

    /// A contact capsule from core-relative (ax, ay)–(bx, by).
    pub(crate) fn capsule(&self, ax: f32, ay: f32, bx: f32, by: f32, r: f32) -> Capsule {
        Capsule {
            ax: self.x + ax,
            ay: self.y + ay,
            bx: self.x + bx,
            by: self.y + by,
            r,
        }
    }

    /// The live part `id`'s position, if it is alive.
    pub(crate) fn part_at(&self, id: usize) -> Option<(f32, f32)> {
        self.parts.get(id).filter(|p| p.alive).map(|p| (p.x, p.y))
    }

    /// Sets a telegraph on part `id` if it is alive.
    pub(crate) fn part_telegraph(&mut self, id: usize, t: Telegraph) {
        if let Some(p) = self.parts.get_mut(id).filter(|p| p.alive) {
            p.telegraph = Some(t);
        }
    }
}

/// Every boss enters from here, above the field.
pub const ENTRANCE_Y: f32 = -90.0;
/// A timed-out boss leaves upward at this speed (§10.1).
pub const RETREAT_SPEED: f32 = 200.0;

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

/// Credits a destroyed part drops (§6.1, checked against the §6.3 rows).
pub fn part_credits(kind: PartKind) -> u32 {
    match kind {
        PartKind::SentinelWing => 20,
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
            // The Crucible's surviving arms break off harmlessly (§10.3).
            if let Some(b) = self
                .boss
                .as_mut()
                .filter(|b| b.kind == BossKind::Crucible && phase == 3)
            {
                for p in &mut b.parts {
                    p.alive = false;
                    p.telegraph = None;
                }
            }
            self.add_hitstop(PHASE_BREAK_HITSTOP);
            self.auto_cancel(CancelCause::PhaseBreak);
            self.chain_add(10);
            self.events
                .push(GameEvent::BossPhaseChanged { boss: kind, phase });
        }
        self.check_overload();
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
        let table: &[f32] = match self.kind {
            BossKind::Warden => &super::warden::PHASE_HP,
            BossKind::Crucible => &super::crucible::PHASE_HP,
            BossKind::Megalith => &super::megalith::PHASE_HP,
            BossKind::Sentinel | BossKind::SentinelMk2 => return self.phase_max_hp,
        };
        table[(n as usize - 1).min(table.len() - 1)]
    }
}

impl Game {
    /// One boss tick (§10 shared rules): the entrance under the WARNING,
    /// the phase-start blend to the movement formula, the phase timeline
    /// (frozen under a shockwave and during a phase break) and the retreat.
    pub(crate) fn tick_boss(&mut self, frozen: bool) {
        let Some(mut b) = self.boss.take() else {
            return;
        };
        b.prev_x = b.x;
        b.prev_y = b.y;
        b.hit_flash = b.hit_flash.saturating_sub(1);
        match self.state {
            GameState::Playing(PlayPhase::MidBossWarning | PlayPhase::BossWarning) => {
                let k = smoothstep(b.entrance_progress);
                let (sx, sy) = formula(&b);
                b.x = sx;
                b.y = ENTRANCE_Y + (sy - ENTRANCE_Y) * k;
                b.from = (b.x, b.y);
            }
            GameState::Playing(PlayPhase::MidBoss | PlayPhase::Boss) if !b.retreating => {
                b.fight_ticks += 1;
                b.timeout_ticks_left = b.timeout_ticks_left.saturating_sub(1);
                if b.phase > 1 && b.t == PHASE_BREAK_TICKS {
                    b.invulnerable = false;
                }
                if b.overload.is_none() {
                    b.blend_to(formula(&b));
                }
                if !frozen {
                    b.age_telegraphs();
                    if b.overload.is_some() {
                        self.megalith_overload(&mut b);
                    } else if b.phase == 1 || b.t >= PHASE_BREAK_TICKS {
                        let since = if b.phase == 1 {
                            b.t
                        } else {
                            b.t - PHASE_BREAK_TICKS
                        };
                        self.boss_timeline(&mut b, since);
                    }
                }
                b.t += 1;
            }
            GameState::Playing(PlayPhase::BossDefeated) if b.retreating => {
                b.y -= RETREAT_SPEED / 120.0;
            }
            _ => {}
        }
        attach(&mut b);
        self.boss = Some(b);
    }

    /// The phase timeline of `b` at `since` ticks after its loop start.
    fn boss_timeline(&mut self, b: &mut Boss, since: u32) {
        let started = match b.kind {
            BossKind::Sentinel | BossKind::SentinelMk2 => self.sentinel_timeline(b, since),
            BossKind::Warden => self.warden_timeline(b, since),
            BossKind::Crucible => self.crucible_timeline(b, since),
            BossKind::Megalith => self.megalith_timeline(b, since),
        };
        if let Some(pattern) = started {
            b.pattern = pattern;
            self.events.push(GameEvent::BossPattern {
                boss: b.kind,
                pattern,
            });
        }
    }

    /// An `Emitter` aimed at the player core.
    pub(crate) fn emitter(&mut self) -> super::patterns::Emitter<'_> {
        super::patterns::Emitter {
            bullets: &mut self.enemy_bullets,
            telemetry: &mut self.telemetry,
            player: (self.player.x, self.player.y),
        }
    }
}

/// Where `b` wants to be at its phase time (§10 Movement).
fn formula(b: &Boss) -> (f32, f32) {
    let s = b.t as f32 / 120.0;
    let sway = |amp: f32, w: f32| 300.0 + amp * (w * s).sin();
    match (b.kind, b.phase) {
        (BossKind::Sentinel | BossKind::SentinelMk2, _) => (sway(110.0, 0.6), 170.0),
        (BossKind::Warden, p) => super::warden::formula(p, b.t),
        (BossKind::Crucible, 1) => (sway(60.0, 0.3), 170.0),
        (BossKind::Crucible, 2) => (300.0, 170.0),
        (BossKind::Crucible, _) => (sway(140.0, 0.45), 190.0),
        (BossKind::Megalith, 1 | 2) => (sway(80.0, 0.25), 150.0),
        (BossKind::Megalith, _) => (sway(100.0, 0.35), 210.0),
    }
}

/// Parts and hull capsules follow the core.
fn attach(b: &mut Boss) {
    match b.kind {
        BossKind::Sentinel | BossKind::SentinelMk2 => super::sentinel::attach(b),
        BossKind::Warden => super::warden::attach(b),
        BossKind::Crucible => super::crucible::attach(b),
        BossKind::Megalith => super::megalith::attach(b),
    }
}
