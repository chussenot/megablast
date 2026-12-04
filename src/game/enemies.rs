//! Regular enemies (§7): per-kind data, `Path` movement, per-kind state,
//! telegraphs, and the universal fire rules of §7.3 and §8.

use super::bullets::BulletKind;
use super::patterns::{self, Emitter, DOWN};
use super::telegraph::{Telegraph, TelegraphShape};
use crate::events::GameEvent;
use crate::levels::{Edge, EnemyKind, Ov, Path, PatternId, SectorDefaults, Side};
use std::f32::consts::{FRAC_PI_2, PI};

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

/// Ticks per second.
const TPS: f32 = 120.0;
fn ticks(s: f32) -> u16 {
    (s * TPS).round() as u16
}

/// §7.3 rule 1: on screen this long before any telegraph.
pub const ONSCREEN_TICKS: u16 = 30;
/// §8 rule 2: a regular first volley waits while the core is this close.
pub const FIRST_VOLLEY_RADIUS: f32 = 96.0;
/// A first volley delayed this long is a wave-placement bug (§13).
const FIRST_VOLLEY_LATE: u16 = 240;
/// `EnemyDamaged` at most once per this many ticks per enemy.
pub const DAMAGED_EVENT_TICKS: u32 = 6;

// Movement (§7.2, §9.2).
const HOOK_DOWN: f32 = 140.0;
const HOOK_UP: f32 = 160.0;
const HOOK_RADIUS: f32 = 48.0;
const HOOK_TURN_S: f32 = 1.1;
const SWEEP_Y: f32 = 160.0;
const SWEEP_RADIUS: f32 = 220.0;
const HOLD_WEAVE_W: f32 = 1.2;
const CROSS_W: f32 = 2.0;
const LANCER_ENTER: f32 = 220.0;
const LANCER_WAIT: u16 = 36;
const LANCER_TELEGRAPH: u16 = 60;

// Attacks (§7.2, §9.3).
const SKIFF_SPEED: f32 = 240.0;
const SKIFF_TELEGRAPH: u16 = 36;
const LANCER_SPREAD_DEG: f32 = 15.0;
const LANCER_SPREAD_SPEED: f32 = 210.0;
const RISER_SPEED: f32 = 200.0;
const RISER_TELEGRAPH: u16 = 48;
const RISER_SECOND: u16 = 96;
const LOOM_TELEGRAPH: u16 = 42;
const LOOM_ALT_DEG: f32 = 5.0;
const CURTAIN_COUNT: u8 = 7;
const CURTAIN_STEP_DEG: f32 = 12.0;
const CURTAIN_SPEED: f32 = 110.0;
const CURTAIN_INTERVAL_S: f32 = 1.2;
const BASTION_TELEGRAPH: u16 = 48;
const BASTION_GAP: u16 = 12;
const BASTION_SPREAD_DEG: f32 = 10.0;
const BULWARK_RING_SPEED: f32 = 130.0;
const BULWARK_RING_TELEGRAPH: u16 = 72;
const BULWARK_RING_TURN_DEG: f32 = 10.0;
const BULWARK_AIMED_SPEED: f32 = 210.0;
const BULWARK_AIMED_TELEGRAPH: u16 = 36;
/// Ring every 1.8 s; the aimed volley lands halfway between rings.
const BULWARK_RING_TO_AIMED: u16 = 144;
const BULWARK_AIMED_TO_RING: u16 = 72;

/// Descent and exit speeds on a `Hold` path (§9.2).
fn hold_speeds(kind: EnemyKind) -> (f32, f32) {
    match kind {
        EnemyKind::Bulwark => (90.0, 90.0),
        _ => (120.0, 140.0),
    }
}

/// Lancer state (§7.2 `Perch`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum LancerState {
    Enter,
    Wait(u16),
    Telegraph,
    Dive { angle: f32 },
}

/// Per-kind attack state (§7.3 rule 8).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Ai {
    Mote,
    Skiff {
        shots: u8,
    },
    Lancer(LancerState),
    Riser {
        volleys: u8,
        refire: u16,
    },
    Loom {
        volleys: u32,
    },
    Bastion {
        burst_left: u8,
        burst_t: u16,
        aim: f32,
    },
    Bulwark {
        ring_next: bool,
        rings: u32,
    },
}

/// Path progress.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Motion {
    pub path: Path,
    pub edge: Edge,
    pub x0: f32,
    pub y0: f32,
    /// Ticks on the current leg.
    pub t: u32,
    pub leg: u8,
    /// Where the current leg started.
    pub lx: f32,
    pub ly: f32,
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
    pub(crate) motion: Motion,
    pub(crate) ai: Ai,
    pub(crate) def: &'static SectorDefaults,
    pub(crate) pattern: Option<PatternId>,
    /// Ticks fully on screen.
    onscreen_ticks: u16,
    /// Ticks until the next attack may start its telegraph.
    next_attack: u16,
    fired_once: bool,
    /// Ticks the first volley has waited on the 96 px rule.
    first_wait: u16,
    /// Age of the last `EnemyDamaged` event.
    pub(crate) last_damaged: Option<u32>,
    /// Sent away by a boss gate (§9.1): silent and worth nothing.
    pub(crate) leaving: Leaving,
}

/// How a leftover leaves when a boss gate closes (§9.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaving {
    No,
    /// A flyer heading up at `FLEE_SPEED`.
    Flee,
    /// A Ground enemy fading out; ticks left.
    Retract(u8),
}

/// Leftover flyers flee upward at 240 px/s (§9.1).
pub const FLEE_SPEED: f32 = 240.0;
/// Leftover Ground enemies fade out over 0.5 s (§9.1).
pub const RETRACT_TICKS: u8 = 60;

impl Enemy {
    /// Sends a leftover away when a gate closes.
    pub(crate) fn leave(&mut self) {
        self.telegraph = None;
        self.entered = true;
        self.leaving = if self.motion.path == Path::Ground {
            Leaving::Retract(RETRACT_TICKS)
        } else {
            Leaving::Flee
        };
    }
}

/// Ticks between a kind's volleys, for the group fire stagger (§7.3
/// rule 9); 0 for kinds without a repeating attack.
pub fn fire_interval(kind: EnemyKind, def: &SectorDefaults) -> u16 {
    match kind {
        EnemyKind::Loom => ticks(def.loom_interval_s),
        EnemyKind::Bastion => ticks(def.bastion_interval_s),
        EnemyKind::Bulwark => BULWARK_RING_TO_AIMED + BULWARK_AIMED_TO_RING,
        _ => 0,
    }
}

/// Where an enemy entering from `edge` at `offset` spawns: just outside,
/// at r + 4 px (§7.3 rule 2).
pub fn entry_point(edge: Edge, offset: f32, r: f32) -> (f32, f32) {
    let m = r + 4.0;
    match edge {
        Edge::Top => (offset, -m),
        Edge::Bottom => (offset, super::PLAYFIELD_HEIGHT + m),
        Edge::Left => (-m, offset),
        Edge::Right => (super::PLAYFIELD_WIDTH + m, offset),
    }
}

/// The kind's default path when none is scripted.
pub fn default_path(kind: EnemyKind) -> Path {
    match kind {
        EnemyKind::Mote => Path::Fall { v: 90.0 },
        EnemyKind::Skiff => Path::Cross {
            v: 170.0,
            amp: 20.0,
        },
        EnemyKind::Lancer => Path::Perch { at: 130.0 },
        EnemyKind::Riser => Path::Rise { v: 150.0 },
        EnemyKind::Loom => Path::Hold {
            y: 170.0,
            time_s: 6.0,
            amp: 40.0,
        },
        EnemyKind::Bastion => Path::Ground,
        EnemyKind::Bulwark => Path::Hold {
            y: 150.0,
            time_s: 9.0,
            amp: 60.0,
        },
    }
}

/// The edge a kind enters from by default.
pub fn default_edge(kind: EnemyKind) -> Edge {
    match kind {
        EnemyKind::Riser => Edge::Bottom,
        EnemyKind::Skiff => Edge::Left,
        _ => Edge::Top,
    }
}

/// An S1 enemy at (x, y) on its default path (tests and tools).
pub fn spawn(id: u32, kind: EnemyKind, x: f32, y: f32, _px: f32, _py: f32) -> Enemy {
    let def = &crate::levels::S1_DEFAULTS;
    let path = default_path(kind);
    spawn_with(id, kind, (x, y), default_edge(kind), path, def, Ov::NONE, 0)
}

/// An enemy at `at` entering from `edge` on `path`, with the sector's
/// tuning, the wave's overrides and its group fire stagger (§7.3 rule 9).
#[allow(clippy::too_many_arguments)]
pub fn spawn_with(
    id: u32,
    kind: EnemyKind,
    (x, y): (f32, f32),
    edge: Edge,
    path: Path,
    def: &'static SectorDefaults,
    ov: Ov,
    stagger: u16,
) -> Enemy {
    let st = stats(kind);
    let mul = if kind == EnemyKind::Mote {
        1.0
    } else {
        def.hp_mul
    };
    let hp = st.hp * mul * ov.hp_mul;
    let ai = match kind {
        EnemyKind::Mote => Ai::Mote,
        EnemyKind::Skiff => Ai::Skiff { shots: 0 },
        EnemyKind::Lancer => Ai::Lancer(LancerState::Enter),
        EnemyKind::Riser => Ai::Riser {
            volleys: 0,
            refire: 0,
        },
        EnemyKind::Loom => Ai::Loom { volleys: 0 },
        EnemyKind::Bastion => Ai::Bastion {
            burst_left: 0,
            burst_t: 0,
            aim: DOWN,
        },
        EnemyKind::Bulwark => Ai::Bulwark {
            ring_next: true,
            rings: 0,
        },
    };
    let facing = match edge {
        Edge::Top => DOWN,
        Edge::Bottom => 0.0,
        Edge::Left => FRAC_PI_2,
        Edge::Right => -FRAC_PI_2,
    };
    Enemy {
        id,
        kind,
        x,
        y,
        prev_x: x,
        prev_y: y,
        radius: st.radius,
        hp,
        max_hp: hp,
        hit_flash: 0,
        facing,
        on_screen: false,
        telegraph: None,
        age: 0,
        entered: false,
        motion: Motion {
            path,
            edge,
            x0: x,
            y0: y,
            t: 0,
            leg: 0,
            lx: x,
            ly: y,
        },
        ai,
        def,
        pattern: ov.pattern,
        onscreen_ticks: 0,
        next_attack: stagger,
        fired_once: false,
        first_wait: 0,
        last_damaged: None,
        leaving: Leaving::No,
    }
}

/// Fully inside the playfield.
pub fn fully_on_screen(x: f32, y: f32, r: f32) -> bool {
    x - r >= 0.0
        && x + r <= super::PLAYFIELD_WIDTH
        && y - r >= 0.0
        && y + r <= super::PLAYFIELD_HEIGHT
}

/// Sign toward the screen centre from x.
fn toward_centre(x: f32) -> f32 {
    if x <= super::PLAYFIELD_WIDTH / 2.0 {
        1.0
    } else {
        -1.0
    }
}

impl Enemy {
    /// Starts the next leg of the path from the current position.
    fn next_leg(&mut self) {
        let m = &mut self.motion;
        m.leg += 1;
        m.t = 0;
        m.lx = self.x;
        m.ly = self.y;
    }

    /// One tick of `Path` movement (§9.2).
    fn advance_path(&mut self, scroll_dy: f32, dt: f32) {
        self.motion.t += 1;
        let m = self.motion;
        let t = m.t as f32 / TPS;
        match m.path {
            Path::Fall { v } => self.y += v * dt,
            Path::Sine { v, amp, w } => {
                self.y += v * dt;
                self.x = m.x0 + amp * (w * t).sin();
            }
            Path::Sweep { to, v } => {
                let s = if to == Side::Right { 1.0 } else { -1.0 };
                match m.leg {
                    0 if self.y + v * dt >= SWEEP_Y => {
                        self.y = SWEEP_Y;
                        self.next_leg();
                    }
                    0 => self.y += v * dt,
                    1 => {
                        let phi = (v * t / SWEEP_RADIUS).min(FRAC_PI_2);
                        let cx = m.lx + s * SWEEP_RADIUS;
                        self.x = cx - s * SWEEP_RADIUS * phi.cos();
                        self.y = m.ly + SWEEP_RADIUS * phi.sin();
                        if phi >= FRAC_PI_2 {
                            self.next_leg();
                        }
                    }
                    _ => self.x += s * v * dt,
                }
            }
            Path::Hook { turn_y } => match m.leg {
                0 if self.y + HOOK_DOWN * dt >= turn_y => {
                    self.y = turn_y;
                    self.next_leg();
                }
                0 => self.y += HOOK_DOWN * dt,
                1 => {
                    let s = toward_centre(m.lx);
                    let phi = (PI * t / HOOK_TURN_S).min(PI);
                    let cx = m.lx + s * HOOK_RADIUS;
                    self.x = cx - s * HOOK_RADIUS * phi.cos();
                    self.y = m.ly + HOOK_RADIUS * phi.sin();
                    if phi >= PI {
                        self.next_leg();
                    }
                }
                _ => self.y -= HOOK_UP * dt,
            },
            Path::Hold { y, time_s, amp } => {
                let (down, up) = hold_speeds(self.kind);
                match m.leg {
                    0 if self.y + down * dt >= y => {
                        self.y = y;
                        self.next_leg();
                    }
                    0 => self.y += down * dt,
                    1 => {
                        self.x = m.lx + amp * (HOLD_WEAVE_W * t).sin();
                        if t >= time_s {
                            self.next_leg();
                        }
                    }
                    _ => self.y -= up * dt,
                }
            }
            Path::Cross { v, amp } => {
                let s = if m.edge == Edge::Right { -1.0 } else { 1.0 };
                self.x += s * v * dt;
                self.y = m.y0 + amp * (CROSS_W * t).sin();
            }
            Path::Rise { v } => self.y -= v * dt,
            Path::Ground => self.y += scroll_dy,
            Path::Perch { at } => self.advance_lancer(at, dt),
        }
    }

    /// The Lancer's enter → wait → telegraph → dive cycle (§7.2): from the
    /// top it perches at y = at, from a side at x = at.
    fn advance_lancer(&mut self, at: f32, dt: f32) {
        match self.ai {
            Ai::Lancer(LancerState::Enter) => {
                let step = LANCER_ENTER * dt;
                let side = matches!(self.motion.edge, Edge::Left | Edge::Right);
                let pos = if side { &mut self.x } else { &mut self.y };
                let d = at - *pos;
                if d.abs() <= step {
                    *pos = at;
                    self.ai = Ai::Lancer(LancerState::Wait(LANCER_WAIT));
                } else {
                    *pos += step * d.signum();
                }
            }
            Ai::Lancer(LancerState::Dive { angle }) => {
                let (dx, dy) = patterns::dir(angle);
                let v = self.def.lancer_dive;
                self.x += dx * v * dt;
                self.y += dy * v * dt;
            }
            _ => {}
        }
    }
}

/// What an enemy needs from the world for one tick.
pub struct World<'a> {
    pub emitter: Emitter<'a>,
    pub events: &'a mut Vec<GameEvent>,
    pub scroll_dy: f32,
    /// A shockwave is active: fire timers and telegraphs freeze (§4).
    pub fire_frozen: bool,
}

/// Moves every enemy and runs its attacks (§7).
pub fn update(enemies: &mut [Enemy], w: &mut World, dt: f32) {
    for e in enemies.iter_mut() {
        e.prev_x = e.x;
        e.prev_y = e.y;
        e.age += 1;
        e.hit_flash = e.hit_flash.saturating_sub(1);
        match e.leaving {
            Leaving::No => {}
            Leaving::Flee => {
                e.y -= FLEE_SPEED * dt;
                continue;
            }
            Leaving::Retract(n) => {
                e.leaving = Leaving::Retract(n.saturating_sub(1));
                continue;
            }
        }
        e.advance_path(w.scroll_dy, dt);
        e.on_screen = fully_on_screen(e.x, e.y, e.radius);
        e.entered |= e.on_screen;
        e.onscreen_ticks = if e.on_screen {
            e.onscreen_ticks.saturating_add(1)
        } else {
            0
        };
        match e.ai {
            Ai::Bastion { .. } => {
                let (px, py) = w.emitter.player;
                e.facing = patterns::aim(e.x, e.y, px, py);
            }
            Ai::Lancer(LancerState::Dive { angle }) => e.facing = angle,
            _ => {}
        }
        if !w.fire_frozen {
            attack(e, w);
        }
    }
}

/// Starts telegraph `shape` of `duration`, with its event.
fn telegraph(e: &mut Enemy, events: &mut Vec<GameEvent>, duration: u16, shape: TelegraphShape) {
    e.telegraph = Some(Telegraph::new(duration, shape));
    events.push(GameEvent::EnemyTelegraph {
        id: e.id,
        kind: e.kind,
        x: e.x,
        y: e.y,
        shape,
        duration,
    });
}

/// Records one emission (`EnemyFired`) and the off-screen invariant.
fn fired(e: &mut Enemy, w: &mut World, count: u16, bullet: BulletKind) {
    e.fired_once = true;
    if !e.on_screen {
        w.emitter.telemetry.offscreen_fire += count as u64;
    }
    if count == 0 {
        return;
    }
    w.events.push(GameEvent::EnemyFired {
        id: e.id,
        kind: e.kind,
        x: e.x,
        y: e.y,
        bullets: count,
        bullet,
    });
}

/// May a new telegraph start? §7.3 rule 1 and the §8 rule 2 first-volley
/// wait (Bulwarks exempt).
fn may_start(e: &mut Enemy, w: &mut World) -> bool {
    if !e.on_screen || e.onscreen_ticks < ONSCREEN_TICKS {
        return false;
    }
    if e.next_attack > 0 {
        e.next_attack -= 1;
        return false;
    }
    if e.fired_once || e.kind == EnemyKind::Bulwark {
        return true;
    }
    let (px, py) = w.emitter.player;
    if (e.x - px).hypot(e.y - py) < FIRST_VOLLEY_RADIUS {
        e.first_wait = e.first_wait.saturating_add(1);
        if e.first_wait == FIRST_VOLLEY_LATE {
            w.emitter.telemetry.first_volley_late += 1;
        }
        return false;
    }
    true
}

/// Telegraph progress, releases, and new telegraphs for one enemy.
fn attack(e: &mut Enemy, w: &mut World) {
    // Bastion bursts and Riser second volleys run after their telegraph.
    match e.ai {
        Ai::Bastion {
            burst_left,
            burst_t,
            aim,
        } if burst_left > 0 => {
            if burst_t == 0 && e.on_screen {
                bastion_shot(e, w);
            } else {
                let burst_t = burst_t.saturating_sub(1);
                e.ai = Ai::Bastion {
                    burst_left,
                    burst_t,
                    aim,
                };
            }
        }
        Ai::Riser { volleys, refire } if refire > 0 => {
            e.ai = Ai::Riser {
                volleys,
                refire: refire - 1,
            };
            if refire == 1 && e.on_screen {
                riser_volley(e, w);
            }
        }
        _ => {}
    }
    if let Some(t) = &mut e.telegraph {
        t.ticks += 1;
        if t.ticks >= t.duration {
            e.telegraph = None;
            if e.on_screen {
                release(e, w);
            }
        }
        return;
    }
    // Per-kind readiness beyond the universal rules.
    let ready = match e.ai {
        Ai::Mote | Ai::Lancer(_) => matches!(e.ai, Ai::Lancer(LancerState::Wait(_))),
        Ai::Skiff { shots } => {
            let across = (e.x - e.motion.x0).abs() / super::PLAYFIELD_WIDTH;
            e.def
                .skiff_shots
                .get(shots as usize)
                .is_some_and(|&f| across >= f)
        }
        Ai::Riser { volleys, .. } => volleys == 0,
        Ai::Loom { .. } => true,
        Ai::Bastion { burst_left, .. } => burst_left == 0,
        Ai::Bulwark { .. } => matches!(e.motion.path, Path::Hold { .. }) && e.motion.leg == 1,
    };
    if let Ai::Lancer(LancerState::Wait(n)) = e.ai {
        if n > 0 {
            e.ai = Ai::Lancer(LancerState::Wait(n - 1));
            return;
        }
    }
    if !ready || !may_start(e, w) {
        return;
    }
    let (px, py) = w.emitter.player;
    let aim = patterns::aim(e.x, e.y, px, py);
    let events = &mut *w.events;
    match e.ai {
        Ai::Mote => {}
        Ai::Skiff { .. } => telegraph(
            e,
            events,
            SKIFF_TELEGRAPH,
            TelegraphShape::AimLine { angle: aim },
        ),
        Ai::Lancer(_) => {
            // The dive aim locks at telegraph start (§8 rule 3).
            e.ai = Ai::Lancer(LancerState::Telegraph);
            e.facing = aim;
            let shape = TelegraphShape::AimLine { angle: aim };
            telegraph(e, events, LANCER_TELEGRAPH, shape);
        }
        Ai::Riser { .. } => telegraph(e, events, RISER_TELEGRAPH, TelegraphShape::Flash),
        Ai::Loom { volleys } => {
            let (count, step, interval) = loom_fan(e);
            let angle = DOWN + loom_offset(e, volleys);
            e.next_attack = interval;
            let shape = TelegraphShape::Fan { angle, step, count };
            telegraph(e, events, LOOM_TELEGRAPH, shape);
        }
        Ai::Bastion { .. } => {
            e.next_attack = ticks(e.def.bastion_interval_s);
            let shape = TelegraphShape::AimLine { angle: aim };
            telegraph(e, events, BASTION_TELEGRAPH, shape)
        }
        Ai::Bulwark { ring_next, rings } => {
            if ring_next {
                e.next_attack = BULWARK_RING_TO_AIMED;
                let angle0 = rings as f32 * BULWARK_RING_TURN_DEG.to_radians();
                let count = e.def.bulwark_ring;
                let shape = TelegraphShape::Ring { count, angle0 };
                telegraph(e, events, BULWARK_RING_TELEGRAPH, shape);
            } else {
                e.next_attack = BULWARK_AIMED_TO_RING;
                let step = e.def.bulwark_aimed_step_deg.to_radians();
                let count = e.def.bulwark_aimed;
                let shape = TelegraphShape::Fan {
                    angle: aim,
                    step,
                    count,
                };
                telegraph(e, events, BULWARK_AIMED_TELEGRAPH, shape);
            }
        }
    }
}

/// Loom fan: (count, step rad, interval ticks); the curtain override is
/// a slower 7-Orb fan (§7.2).
fn loom_fan(e: &Enemy) -> (u8, f32, u16) {
    if e.pattern == Some(PatternId::LoomCurtain) {
        let step = CURTAIN_STEP_DEG.to_radians();
        return (CURTAIN_COUNT, step, ticks(CURTAIN_INTERVAL_S));
    }
    let d = e.def;
    (
        d.loom_count,
        d.loom_step_deg.to_radians(),
        ticks(d.loom_interval_s),
    )
}

/// S3 Looms offset alternate volleys by 5°.
fn loom_offset(e: &Enemy, volleys: u32) -> f32 {
    if e.def.loom_alternate && volleys % 2 == 1 {
        LOOM_ALT_DEG.to_radians()
    } else {
        0.0
    }
}

/// One shot of a Bastion burst at the burst's locked aim.
fn bastion_shot(e: &mut Enemy, w: &mut World) {
    let Ai::Bastion {
        burst_left, aim, ..
    } = e.ai
    else {
        return;
    };
    let def = e.def;
    let n = if def.bastion_spread {
        let step = BASTION_SPREAD_DEG.to_radians();
        let speed = def.bastion_speed;
        w.emitter
            .fan(BulletKind::Pellet, e.x, e.y, aim, step, 3, speed)
    } else {
        w.emitter
            .shot(BulletKind::Pellet, e.x, e.y, aim, def.bastion_speed) as u16
    };
    fired(e, w, n, BulletKind::Pellet);
    e.ai = Ai::Bastion {
        burst_left: burst_left - 1,
        burst_t: BASTION_GAP - 1,
        aim,
    };
}

/// A Riser's aimed volley: a pair at ±spread (2) or an odd fan (3).
fn riser_volley(e: &mut Enemy, w: &mut World) {
    let (px, py) = w.emitter.player;
    let aim = patterns::aim(e.x, e.y, px, py);
    let def = e.def;
    let spread = def.riser_spread_deg.to_radians();
    let step = if def.riser_count == 2 {
        2.0 * spread
    } else {
        spread
    };
    let n = w.emitter.fan(
        BulletKind::Pellet,
        e.x,
        e.y,
        aim,
        step,
        def.riser_count,
        RISER_SPEED,
    );
    fired(e, w, n, BulletKind::Pellet);
}

/// A telegraph has run out: fire (§7.2).
fn release(e: &mut Enemy, w: &mut World) {
    let (px, py) = w.emitter.player;
    let aim = patterns::aim(e.x, e.y, px, py);
    match e.ai {
        Ai::Mote => {}
        Ai::Skiff { shots } => {
            let ok = w
                .emitter
                .shot(BulletKind::Needle, e.x, e.y, aim, SKIFF_SPEED);
            fired(e, w, ok as u16, BulletKind::Needle);
            e.ai = Ai::Skiff { shots: shots + 1 };
        }
        Ai::Lancer(_) => {
            let angle = e.facing;
            e.ai = Ai::Lancer(LancerState::Dive { angle });
            e.fired_once = true;
            if e.def.lancer_spread {
                let step = LANCER_SPREAD_DEG.to_radians();
                let speed = LANCER_SPREAD_SPEED;
                let n = w
                    .emitter
                    .fan(BulletKind::Pellet, e.x, e.y, aim, step, 3, speed);
                fired(e, w, n, BulletKind::Pellet);
            }
        }
        Ai::Riser { .. } => {
            riser_volley(e, w);
            let refire = if e.def.riser_second { RISER_SECOND } else { 0 };
            e.ai = Ai::Riser { volleys: 1, refire };
        }
        Ai::Loom { volleys } => {
            let (count, step, _) = loom_fan(e);
            let speed = if e.pattern == Some(PatternId::LoomCurtain) {
                CURTAIN_SPEED
            } else {
                e.def.loom_speed
            };
            let angle = DOWN + loom_offset(e, volleys);
            let n = w
                .emitter
                .fan(BulletKind::Orb, e.x, e.y, angle, step, count, speed);
            fired(e, w, n, BulletKind::Orb);
            e.ai = Ai::Loom {
                volleys: volleys + 1,
            };
        }
        Ai::Bastion { .. } => {
            // Aim is sampled at the burst's first bullet (§8 rule 3).
            e.ai = Ai::Bastion {
                burst_left: e.def.bastion_burst,
                burst_t: 0,
                aim,
            };
            bastion_shot(e, w);
        }
        Ai::Bulwark { ring_next, rings } => {
            let def = e.def;
            if ring_next {
                let angle0 = rings as f32 * BULWARK_RING_TURN_DEG.to_radians();
                let n = w.emitter.ring(
                    BulletKind::Orb,
                    e.x,
                    e.y,
                    angle0,
                    def.bulwark_ring,
                    BULWARK_RING_SPEED,
                );
                fired(e, w, n, BulletKind::Orb);
                e.ai = Ai::Bulwark {
                    ring_next: false,
                    rings: rings + 1,
                };
            } else {
                let step = def.bulwark_aimed_step_deg.to_radians();
                let n = w.emitter.fan(
                    BulletKind::Pellet,
                    e.x,
                    e.y,
                    aim,
                    step,
                    def.bulwark_aimed,
                    BULWARK_AIMED_SPEED,
                );
                fired(e, w, n, BulletKind::Pellet);
                e.ai = Ai::Bulwark {
                    ring_next: true,
                    rings,
                };
            }
        }
    }
}

pub fn advance_bullets(bullets: &mut [super::Bullet], dt: f32) {
    for b in bullets.iter_mut() {
        b.advance(dt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Game, GameState, Input, PlayPhase};
    use crate::levels::{self, Side};

    const PATHS: [Path; 9] = [
        Path::Fall { v: 90.0 },
        Path::Sine {
            v: 80.0,
            amp: 40.0,
            w: 2.0,
        },
        Path::Sweep {
            to: Side::Right,
            v: 150.0,
        },
        Path::Hook { turn_y: 380.0 },
        Path::Hold {
            y: 170.0,
            time_s: 6.0,
            amp: 50.0,
        },
        Path::Perch { at: 130.0 },
        Path::Cross {
            v: 170.0,
            amp: 20.0,
        },
        Path::Rise { v: 150.0 },
        Path::Ground,
    ];

    fn edge_for(path: Path) -> Edge {
        match path {
            Path::Cross { .. } => Edge::Left,
            Path::Rise { .. } => Edge::Bottom,
            _ => Edge::Top,
        }
    }

    /// Every kind on every path in every sector, with the ship weaving
    /// through them: (game, every EnemyFired).
    fn crowd(sector: u8, ticks: u32) -> (Game, Vec<GameEvent>) {
        let mut g = Game::with_seed(1);
        g.state = GameState::Playing(PlayPhase::Waves);
        g.scroll_speed = 50.0;
        g.player.invuln = u16::MAX;
        let mut fired = Vec::new();
        let mut n = 0;
        for kind in EnemyKind::ALL {
            for path in PATHS {
                n += 1;
                let edge = edge_for(path);
                let offset = match edge {
                    Edge::Top | Edge::Bottom => 40.0 + (n * 37 % 520) as f32,
                    _ => 300.0 + (n * 53 % 400) as f32,
                };
                let at = entry_point(edge, offset, stats(kind).radius);
                let def = levels::defaults(sector);
                let e = spawn_with(n, kind, at, edge, path, def, Ov::NONE, (n % 7) as u16 * 10);
                g.enemies.push(e);
            }
        }
        for t in 0..ticks {
            let input = Input {
                left: (t / 90) % 2 == 0,
                right: (t / 90) % 2 == 1,
                up: (t / 150) % 2 == 0,
                down: (t / 150) % 2 == 1,
                ..Input::default()
            };
            g.tick(&input, crate::FIXED_DT);
            for e in g.events.drain(..) {
                if matches!(e, GameEvent::EnemyFired { .. }) {
                    fired.push(e);
                }
            }
        }
        (g, fired)
    }

    #[test]
    fn no_bullet_comes_from_an_emitter_not_fully_on_screen() {
        for sector in 1..=3 {
            let (g, fired) = crowd(sector, 20 * 120);
            assert!(fired.len() > 20, "sector {sector}: only {}", fired.len());
            assert_eq!(g.telemetry.offscreen_fire, 0);
            for e in fired {
                let GameEvent::EnemyFired { kind, x, y, .. } = e else {
                    unreachable!()
                };
                assert!(
                    fully_on_screen(x, y, stats(kind).radius),
                    "{kind:?} at ({x}, {y})"
                );
            }
        }
    }

    #[test]
    fn every_path_enters_the_field() {
        for kind in EnemyKind::ALL {
            for path in PATHS {
                if matches!(path, Path::Perch { .. }) != (kind == EnemyKind::Lancer) {
                    continue; // Perch is the Lancer's path, and only its.
                }
                let edge = edge_for(path);
                let at = entry_point(edge, 300.0, stats(kind).radius);
                let mut e = spawn_with(1, kind, at, edge, path, &levels::S1_DEFAULTS, Ov::NONE, 0);
                let entered = (0..12 * 120).any(|_| {
                    e.advance_path(50.0 / 120.0, crate::FIXED_DT);
                    fully_on_screen(e.x, e.y, e.radius)
                });
                assert!(entered, "{kind:?} on {path:?} never entered");
            }
        }
    }

    #[test]
    fn a_regular_first_volley_waits_while_the_core_is_within_96_px() {
        let mut g = Game::with_seed(1);
        g.state = GameState::Playing(PlayPhase::Waves);
        g.scroll_speed = 0.0;
        g.player.invuln = u16::MAX;
        let mut e = spawn(1, EnemyKind::Loom, 300.0, 300.0, 0.0, 0.0);
        e.motion.leg = 1; // holding
        g.enemies.push(e);
        g.player.x = 300.0;
        g.player.y = 300.0 + 60.0;
        let fires = |g: &Game| {
            g.events
                .iter()
                .filter(|e| matches!(e, GameEvent::EnemyFired { .. }))
                .count()
        };
        for _ in 0..600 {
            g.player.y = 360.0;
            g.tick(&Input::default(), crate::FIXED_DT);
            assert_eq!(fires(&g), 0, "fired with the core 60 px away");
        }
        g.player.y = 700.0;
        for _ in 0..120 {
            g.tick(&Input::default(), crate::FIXED_DT);
        }
        assert!(fires(&g) > 0);
        assert_eq!(g.telemetry.first_volley_late, 1);
    }

    #[test]
    fn bullets_spawning_within_24_px_of_the_core_are_skipped() {
        let mut bullets = Vec::new();
        let mut telemetry = crate::game::Telemetry::default();
        let mut em = Emitter {
            bullets: &mut bullets,
            telemetry: &mut telemetry,
            player: (300.0, 300.0),
        };
        assert!(!em.shot(BulletKind::Pellet, 310.0, 310.0, 0.0, 200.0));
        assert!(em.shot(BulletKind::Pellet, 300.0, 330.0, 0.0, 200.0));
        assert_eq!((telemetry.telefrag_skips, bullets.len()), (1, 1));
    }

    #[test]
    fn kinds_have_their_own_radii_and_sector_hp() {
        let mote = spawn_with(
            1,
            EnemyKind::Mote,
            (0.0, 0.0),
            Edge::Top,
            Path::Ground,
            &levels::S3_DEFAULTS,
            Ov::NONE,
            0,
        );
        assert_eq!((mote.radius, mote.max_hp), (10.0, 8.0));
        let loom = spawn_with(
            1,
            EnemyKind::Loom,
            (0.0, 0.0),
            Edge::Top,
            Path::Ground,
            &levels::S3_DEFAULTS,
            Ov::NONE,
            0,
        );
        assert_eq!((loom.radius, loom.max_hp), (15.0, 160.0));
    }
}
