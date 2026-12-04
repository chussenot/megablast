//! Event-stamped FX (ART_DIRECTION §4): every effect is a closed-form
//! function of its event's world-time age, so FX freeze for pause and
//! hitstop. All FX are additive on L8 (the `WARN` border band sits on L2),
//! emitted in priority order with whole-effect reservations. Flashes
//! covering ≥ 1% of the playfield go through [`limit_flashes`]; shake is
//! [`shake_offset`].

use std::f32::consts::{PI, TAU};

use super::entities::{is_small, silhouette, tier};
use super::frame::{hash01, value_noise, Ctx};
use super::layers::{InstanceSink, Layer};
use super::palette::*;
use super::scene::*;
use super::shapes::*;

/// Peak additive white of any limited flash (§4.6), and in REDUCED.
pub const FLASH_PEAK: f32 = 0.25;
pub const FLASH_PEAK_REDUCED: f32 = 0.08;
/// Flashes per rolling second, and the merge window.
pub const FLASHES_PER_S: usize = 3;
pub const FLASH_MERGE_S: f32 = 0.34;

/// Megablast shockwave speed and life (GD, §4.2).
const WAVE_SPEED: f32 = 1250.0;
const WAVE_LIFE: f32 = 0.8;

/// §4.6: requests at times `t` (ascending). Each maps to the accepted
/// flash it plays as: itself, an earlier flash it merged into (< 0.34 s
/// after it), or `None` when 3 flashes already played in the last second.
pub fn limit_flashes(t: &[f32]) -> Vec<Option<usize>> {
    let mut accepted: Vec<usize> = Vec::new();
    t.iter()
        .enumerate()
        .map(|(i, &ti)| {
            if let Some(&last) = accepted.last() {
                if ti - t[last] < FLASH_MERGE_S {
                    return Some(last);
                }
            }
            let recent = accepted.iter().filter(|&&a| ti - t[a] < 1.0).count();
            (recent < FLASHES_PER_S).then(|| {
                accepted.push(i);
                i
            })
        })
        .collect()
}

/// Deterministic per-event random stream (§7.9).
#[derive(Clone, Copy)]
struct Rng(u64);

impl Rng {
    fn new(seed: u64, tick: u64, k: u64, salt: u64) -> Self {
        Self(seed ^ tick.wrapping_mul(0x9E37_79B9) ^ (k << 40) ^ (salt << 52))
    }
    fn at(self, i: u64) -> f32 {
        hash01(self.0, i)
    }
    fn range(self, i: u64, a: f32, b: f32) -> f32 {
        a + (b - a) * self.at(i)
    }
}

/// An additive ring: one `CIRCLE` up to 40 px, tight `ARC`s beyond (§3.1).
fn ring_fx(c: [f32; 2], r: f32, stroke: f32, colour: Srgba, glow: (f32, f32)) -> Vec<Instance> {
    if r <= 0.5 || colour.alpha() <= 0.0 {
        return Vec::new();
    }
    let t = Instance::new(CIRCLE, c, [r, r])
        .stroke(stroke, colour)
        .glow(glow.0, glow.1)
        .flags(ADDITIVE);
    if r <= 40.0 {
        vec![t]
    } else {
        ring(c, r, 0.0, t)
    }
}

fn disc(c: [f32; 2], r: f32, colour: Srgba) -> Instance {
    Instance::new(CIRCLE, c, [r, r])
        .fill(colour)
        .flags(ADDITIVE)
}

/// Vector shatter: `n` edges of `outline` (cycled) fly outward from `c`.
#[allow(clippy::too_many_arguments)]
fn shatter(
    out: &mut Vec<Instance>,
    c: [f32; 2],
    edges: &[[f32; 2]],
    rot: f32,
    n: usize,
    speed: (f32, f32),
    age: f32,
    life: f32,
    colour: Srgba,
    rng: Rng,
) {
    if age >= life || edges.len() < 2 {
        return;
    }
    let fade = 1.0 - age / life;
    for i in 0..n {
        let a = place([0.0, 0.0], rot, edges[i % edges.len()]);
        let b = place([0.0, 0.0], rot, edges[(i + 1) % edges.len()]);
        let mid = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        let len = mid[0].hypot(mid[1]).max(1e-3);
        let jitter = rng.range(i as u64 * 3, -0.4, 0.4);
        let dir = place([0.0, 0.0], jitter, [mid[0] / len, mid[1] / len]);
        let d = rng.range(i as u64 * 3 + 1, speed.0, speed.1) * age;
        let spin = rng.range(i as u64 * 3 + 2, 4.0, 10.0) * age;
        let centre = [c[0] + mid[0] + dir[0] * d, c[1] + mid[1] + dir[1] * d];
        let half = [(b[0] - a[0]) * 0.5, (b[1] - a[1]) * 0.5];
        let ea = place(centre, spin, [-half[0], -half[1]]);
        let eb = place(centre, spin, half);
        out.push(
            capsule_between(ea, eb, 0.75)
                .fill(colour.fade(fade))
                .flags(ADDITIVE),
        );
    }
}

/// Polygon outline of a kind's silhouette (the first, glowing instance).
fn kind_outline(kind: EnemyKind) -> (Vec<[f32; 2]>, f32) {
    let s = silhouette(kind)[0];
    (outline(s.shape, s.half, s.p[3]), s.rot)
}

/// One effect: its priority (lower draws first and is dropped last),
/// its L8 instances and its flash request (start time, element).
struct Effect {
    prio: u8,
    insts: Vec<Instance>,
}

/// L8 priority order (§4.7).
const P_MEGABLAST: u8 = 0;
const P_DEFEAT: u8 = 1;
const P_PHASE: u8 = 2;
const P_DEATH_L: u8 = 3;
const P_DEATH_M: u8 = 4;
const P_DEATH_S: u8 = 5;
const P_GRAZE: u8 = 6;
const P_SPARK: u8 = 7;

#[derive(Clone, Copy)]
enum Death {
    S,
    M,
    L,
}

fn death(
    c: [f32; 2],
    class: Death,
    age: f32,
    colour: Srgba,
    edges: (&[[f32; 2]], f32),
    rng: Rng,
    flash: Option<f32>,
) -> Vec<Instance> {
    let mut v = Vec::new();
    match class {
        Death::S => {
            if age < 0.06 {
                v.push(disc(c, 12.0, HOT_CORE.a(0.5 * (1.0 - age / 0.06))));
            }
            if age < 0.25 {
                let k = age / 0.25;
                v.extend(ring_fx(
                    c,
                    6.0 + 22.0 * k,
                    2.0 - 1.5 * k,
                    colour.fade(1.0 - k),
                    (0.0, 0.0),
                ));
            }
            shatter(
                &mut v,
                c,
                edges.0,
                edges.1,
                4,
                (90.0, 160.0),
                age,
                0.35,
                colour,
                rng,
            );
        }
        Death::M => {
            if age < 0.08 {
                v.push(disc(c, 20.0, HOT_CORE.a(0.5 * (1.0 - age / 0.08))));
            }
            if age < 0.35 {
                let k = age / 0.35;
                v.extend(ring_fx(
                    c,
                    8.0 + 40.0 * k,
                    2.0 - 1.5 * k,
                    colour.fade(1.0 - k),
                    (0.0, 0.0),
                ));
            }
            let a2 = age - 0.06;
            if (0.0..0.29).contains(&a2) {
                let k = a2 / 0.29;
                v.extend(ring_fx(
                    c,
                    4.0 + 28.0 * k,
                    1.5 - k,
                    colour.fade(1.0 - k),
                    (0.0, 0.0),
                ));
            }
            let n = edges.0.len().clamp(4, 10);
            shatter(
                &mut v,
                c,
                edges.0,
                edges.1,
                n,
                (60.0, 140.0),
                age,
                0.5,
                colour,
                rng,
            );
        }
        Death::L => {
            if let Some(peak) = flash {
                if age < 0.10 {
                    v.push(disc(c, 40.0, HOT_CORE.a(peak * (1.0 - age / 0.10))));
                }
            }
            for k in 0..3 {
                let a = age - 0.07 * k as f32;
                if (0.0..0.5).contains(&a) {
                    let f = a / 0.5;
                    v.extend(ring_fx(
                        c,
                        10.0 + 80.0 * f,
                        2.5 - 2.0 * f,
                        colour.fade(1.0 - f),
                        (0.0, 0.0),
                    ));
                }
            }
            let hex = outline(HEXAGON, [20.0, 20.0], 0.0);
            shatter(
                &mut v,
                c,
                &hex,
                0.0,
                16,
                (60.0, 180.0),
                age,
                0.9,
                colour,
                rng,
            );
            for k in 0..3u64 {
                let delay = rng.range(100 + k, 0.0, 0.4);
                let off = [
                    rng.range(110 + k, -30.0, 30.0),
                    rng.range(120 + k, -30.0, 30.0),
                ];
                if age > delay {
                    let sub = Rng(rng.0 ^ (k + 1) << 8);
                    v.extend(death(
                        [c[0] + off[0], c[1] + off[1]],
                        Death::M,
                        age - delay,
                        colour,
                        (&hex, 0.0),
                        sub,
                        None,
                    ));
                }
            }
        }
    }
    v
}

pub fn build(ctx: &Ctx, sink: &mut InstanceSink) {
    let s = ctx.scene;
    let reduced = ctx.reduced();
    let peak_cap = if reduced {
        FLASH_PEAK_REDUCED
    } else {
        FLASH_PEAK
    };
    let dim = 1.0 - 0.5 * ctx.density;
    let p = &s.player;
    let ship = ctx.lerp_pos([p.prev_x, p.prev_y], [p.x, p.y]);

    // Number each event within its tick for the seeded streams.
    let mut k = 0u64;
    let mut last_tick = u64::MAX;
    let logged: Vec<(f32, u64, u64, &SceneEvent)> = ctx
        .log
        .iter()
        .map(|l| {
            k = if l.tick == last_tick { k + 1 } else { 0 };
            last_tick = l.tick;
            (ctx.age(l.tick), l.tick, k, &l.event)
        })
        .collect();

    // Flash requests, in event order, through the limiter.
    let flashes: Vec<(usize, f32)> = logged
        .iter()
        .enumerate()
        .filter_map(|(i, (age, _, _, e))| flash_peak(e).map(|_| (i, *age)))
        .collect();
    let times: Vec<f32> = flashes.iter().map(|f| -f.1).collect();
    let plays = limit_flashes(&times);
    let flash_of = |i: usize| -> Option<f32> {
        let j = flashes.iter().position(|f| f.0 == i)?;
        let own = plays[j]? == j;
        let merged = plays
            .iter()
            .enumerate()
            .filter(|(_, p)| **p == Some(j))
            .map(|(m, _)| flash_peak(logged[flashes[m].0].3).unwrap_or(0.0))
            .fold(0.0, f32::max);
        own.then_some(merged.min(peak_cap))
    };

    let mut fx: Vec<Effect> = Vec::new();
    let mut sparks = 0;
    let mut grazes = 0;
    for (i, &(age, tick, k, e)) in logged.iter().enumerate().rev() {
        let rng = Rng::new(s.seed, tick, k, 1);
        let push = |fx: &mut Vec<Effect>, prio, insts: Vec<Instance>| {
            if !insts.is_empty() {
                fx.push(Effect { prio, insts });
            }
        };
        match *e {
            SceneEvent::EnemyDamaged { kind, x, y, .. } if age < 0.2 && sparks < 32 => {
                sparks += 1;
                push(&mut fx, P_SPARK, hit_sparks([x, y], age, tier(kind).0, rng));
            }
            SceneEvent::BossDamaged { x, y, .. } if age < 0.2 && sparks < 32 => {
                sparks += 1;
                push(&mut fx, P_SPARK, hit_sparks([x, y], age, T3_RED, rng));
            }
            SceneEvent::EnemyDied {
                kind,
                x,
                y,
                by_megablast,
                facing,
                ..
            } if age < 0.5 => {
                let colour = if by_megablast { POWER } else { tier(kind).0 };
                let (edges, rot0) = kind_outline(kind);
                let rot = rot0
                    + if matches!(
                        kind,
                        EnemyKind::Lancer | EnemyKind::Bastion | EnemyKind::Skiff
                    ) {
                        facing
                    } else {
                        0.0
                    };
                let (class, prio) = if is_small(kind) {
                    (Death::S, P_DEATH_S)
                } else {
                    (Death::M, P_DEATH_M)
                };
                push(
                    &mut fx,
                    prio,
                    death([x, y], class, age, colour, (&edges, rot), rng, None),
                );
            }
            SceneEvent::BossPartDestroyed { x, y, .. }
            | SceneEvent::BossExplosion { x, y, large: true }
                if age < 0.9 =>
            {
                push(
                    &mut fx,
                    P_DEATH_L,
                    death([x, y], Death::L, age, T3_RED, (&[], 0.0), rng, flash_of(i)),
                );
            }
            SceneEvent::BossExplosion { x, y, large: false } if age < 0.5 => {
                let hex = outline(HEXAGON, [16.0, 16.0], 0.0);
                push(
                    &mut fx,
                    P_DEATH_M,
                    death([x, y], Death::M, age, T3_RED, (&hex, 0.0), rng, None),
                );
            }
            SceneEvent::BossDefeated { x, y } if age < 3.0 => {
                push(
                    &mut fx,
                    P_DEFEAT,
                    boss_defeat(ctx, [x, y], age, rng, flash_of(i), reduced),
                );
            }
            SceneEvent::MegablastFired { x, y } if age < WAVE_LIFE => {
                push(
                    &mut fx,
                    P_MEGABLAST,
                    megablast(ctx, [x, y], age, rng, flash_of(i)),
                );
            }
            // World time stops at GameOver / Victory, so a cancel would
            // freeze mid-ring behind the end screen.
            SceneEvent::BulletsCancelled {
                ref positions,
                pays,
            } if age < 0.1 && !matches!(s.state, ViewState::GameOver | ViewState::Victory) => {
                let colour = if pays { GOLD } else { POWER };
                let k = age / 0.1;
                let v = positions
                    .iter()
                    .flat_map(|&(x, y, _)| {
                        ring_fx(
                            [x, y],
                            3.0 + 6.0 * k,
                            1.5,
                            colour.a(0.5 * (1.0 - k)),
                            (0.0, 0.0),
                        )
                    })
                    .collect();
                push(&mut fx, P_PHASE, v);
            }
            SceneEvent::PlayerHit { x, y, .. } if age < 0.3 => {
                let k = age / 0.3;
                push(
                    &mut fx,
                    P_DEATH_M,
                    ring_fx(
                        [x, y],
                        8.0 + 52.0 * k,
                        2.0,
                        WHITE.a(0.5 * (1.0 - k)),
                        (0.0, 0.0),
                    ),
                );
                if let Some(peak) = flash_of(i) {
                    border_band(sink, (0.2f32).min(peak / FLASH_PEAK * 0.2) * (1.0 - k));
                }
            }
            SceneEvent::PlayerDied { x, y } if age < 1.0 => {
                let mut v = Vec::new();
                let chev = outline(CHEVRON, [14.0, 16.0], 7.0);
                shatter(
                    &mut v,
                    [x, y],
                    &chev,
                    0.0,
                    10,
                    (60.0, 180.0),
                    age,
                    0.9,
                    YOU_CYAN,
                    rng,
                );
                if let Some(peak) = flash_of(i) {
                    if age < 0.12 {
                        v.push(disc([x, y], 40.0, WHITE.a(peak * (1.0 - age / 0.12))));
                        v.push(veil(peak.min(0.12) * (1.0 - age / 0.12)));
                    }
                }
                if age < 0.6 {
                    let k = age / 0.6;
                    v.extend(ring_fx(
                        [x, y],
                        140.0 * k,
                        2.0,
                        WHITE.lerp(YOU_CYAN, k).a(0.6 * (1.0 - k)),
                        (0.0, 0.0),
                    ));
                }
                push(&mut fx, P_DEATH_L, v);
            }
            SceneEvent::Graze { x, y } if age < 0.1 && grazes < 12 => {
                grazes += 1;
                let a = 1.0 - age / 0.1;
                let v = [-0.7f32, 0.7]
                    .iter()
                    .map(|&r| {
                        Instance::new(CAPSULE, [x, y], [0.6, 2.5])
                            .rot(r + rng.at(1) - 0.5)
                            .fill(YOU_HI.a(a))
                            .flags(ADDITIVE)
                    })
                    .collect();
                push(&mut fx, P_GRAZE, v);
            }
            SceneEvent::MegablastReady { .. } if age < 0.3 => {
                let k = age / 0.3;
                push(
                    &mut fx,
                    P_PHASE,
                    ring_fx(
                        ship,
                        10.0 + 24.0 * k,
                        2.0,
                        POWER.a(0.5 * (1.0 - k)),
                        (0.0, 0.0),
                    ),
                );
            }
            SceneEvent::PowerCoreDropped { x, y } if age < 0.3 => {
                let k = age / 0.3;
                push(
                    &mut fx,
                    P_PHASE,
                    ring_fx(
                        [x, y],
                        4.0 + 26.0 * k,
                        2.0,
                        WHITE.a(0.6 * (1.0 - k)),
                        (0.0, 0.0),
                    ),
                );
            }
            SceneEvent::PowerCoreRecovered if age < 0.3 => {
                let k = age / 0.3;
                push(
                    &mut fx,
                    P_PHASE,
                    ring_fx(
                        ship,
                        10.0 + 40.0 * k,
                        2.0,
                        YOU_CYAN.a(0.6 * (1.0 - k)),
                        (0.0, 0.0),
                    ),
                );
            }
            SceneEvent::PowerCoreExpired { x, y } if age < 0.35 => {
                let hex = outline(HEXAGON, [10.0, 10.0], 0.0);
                push(
                    &mut fx,
                    P_DEATH_S,
                    death([x, y], Death::S, age, DEAD, (&hex, 0.0), rng, None),
                );
            }
            SceneEvent::DroneLost { x, y, .. } if age < 0.35 => {
                let chev = outline(CHEVRON, [7.0, 8.0], 3.5);
                push(
                    &mut fx,
                    P_DEATH_S,
                    death([x, y], Death::S, age, YOU_CYAN, (&chev, 0.0), rng, None),
                );
            }
            _ => {}
        }
    }

    // Emit in priority order; a capped effect is skipped whole.
    fx.sort_by_key(|f| f.prio);
    for f in fx {
        if sink.reserve(Layer::L8, f.insts.len()) {
            for inst in f.insts {
                sink.push(Layer::L8, inst.fade(dim));
            }
        }
    }
}

/// The flash peak an event requests, if it covers ≥ 1% of the field.
fn flash_peak(e: &SceneEvent) -> Option<f32> {
    match e {
        SceneEvent::MegablastFired { .. } => Some(0.22),
        SceneEvent::BossDefeated { .. } => Some(0.25),
        SceneEvent::BossPartDestroyed { .. } | SceneEvent::BossExplosion { large: true, .. } => {
            Some(0.5)
        }
        SceneEvent::PlayerDied { .. } => Some(0.5),
        SceneEvent::PlayerHit { .. } => Some(0.2),
        _ => None,
    }
}

/// A full-field additive white veil.
fn veil(a: f32) -> Instance {
    Instance::new(RECT, [300.0, 400.0], [300.0, 400.0])
        .fill(WHITE.a(a))
        .flags(ADDITIVE)
}

/// The 24 px `WARN` border band on L2 (below gameplay).
fn border_band(sink: &mut InstanceSink, a: f32) {
    if a <= 0.0 || !sink.reserve(Layer::L2, 4) {
        return;
    }
    let c = WARN.a(a);
    for (cx, cy, hx, hy) in [
        (300.0, 12.0, 300.0, 12.0),
        (300.0, 788.0, 300.0, 12.0),
        (12.0, 400.0, 12.0, 376.0),
        (588.0, 400.0, 12.0, 376.0),
    ] {
        sink.push(
            Layer::L2,
            Instance::new(RECT, [cx, cy], [hx, hy])
                .fill(c)
                .flags(ADDITIVE),
        );
    }
}

fn hit_sparks(c: [f32; 2], age: f32, colour: Srgba, rng: Rng) -> Vec<Instance> {
    let mut v = Vec::new();
    for i in 0..3u64 {
        let life = rng.range(i * 4, 0.12, 0.20);
        if age >= life {
            continue;
        }
        // ±50° cone pointing back down the shot's path (shots fly up).
        let ang = PI + rng.range(i * 4 + 1, -0.87, 0.87);
        let speed = rng.range(i * 4 + 2, 120.0, 220.0);
        let d = speed / 6.0 * (1.0 - (-6.0 * age).exp());
        let pos = place(c, ang, [0.0, -d]);
        let len = rng.range(i * 4 + 3, 2.0, 3.5);
        let k = age / life;
        v.push(
            Instance::new(CAPSULE, pos, [0.6, len])
                .rot(ang)
                .fill(HOT_CORE.lerp(colour, k).a(1.0 - k))
                .flags(ADDITIVE),
        );
    }
    v
}

fn megablast(ctx: &Ctx, c: [f32; 2], age: f32, rng: Rng, flash: Option<f32>) -> Vec<Instance> {
    let mut v = Vec::new();
    let k = age / WAVE_LIFE;
    let r = ctx
        .scene
        .megablast
        .shockwave
        .map(|w| w.prev_radius + (w.radius - w.prev_radius) * ctx.alpha)
        .unwrap_or(WAVE_SPEED * age);
    if let Some(peak) = flash {
        if age < 0.25 {
            let f = 1.0 - age / 0.25;
            v.push(veil(peak * f * f));
        }
    }
    v.extend(ring_fx(
        c,
        r,
        6.0 - 4.0 * k,
        POWER.a(1.0 - 0.5 * k),
        (18.0, 0.6),
    ));
    v.extend(ring_fx(
        c,
        r - 40.0,
        2.0,
        YOU_CYAN.a(0.5 * (1.0 - k)),
        (0.0, 0.0),
    ));
    if age < 0.3 {
        let f = age / 0.3;
        for i in 0..16u64 {
            let ang = i as f32 * TAU / 16.0 + rng.range(i, -0.1, 0.1);
            let len = rng.range(i + 16, 12.0, 30.0);
            let a = place(c, ang, [0.0, -(r * 0.8)]);
            let b = place(c, ang, [0.0, -(r * 0.8 + len)]);
            v.push(
                capsule_between(a, b, 0.5)
                    .fill(POWER_FRINGE.a(0.7 * (1.0 - f)))
                    .flags(ADDITIVE),
            );
        }
    }
    v
}

fn boss_defeat(
    ctx: &Ctx,
    c: [f32; 2],
    age: f32,
    rng: Rng,
    flash: Option<f32>,
    reduced: bool,
) -> Vec<Instance> {
    let mut v = Vec::new();
    if let Some(peak) = flash {
        if age < 0.3 {
            v.push(veil(peak * (1.0 - age / 0.3)));
        }
    }
    if age < 0.8 {
        let k = age / 0.8;
        v.extend(ring_fx(
            c,
            700.0 * k,
            3.0 - 2.0 * k,
            POWER.a(0.6 * (1.0 - k)),
            (8.0, 0.3),
        ));
    }
    if age < 1.2 {
        let f = 1.0 - age / 1.2;
        for i in 0..64u64 {
            let ang = rng.range(i * 3, 0.0, TAU);
            let r0 = rng.range(i * 3 + 1, 10.0, 110.0);
            let speed = rng.range(i * 3 + 2, 80.0, 260.0);
            let pos = place(c, ang, [0.0, -(r0 + speed * age)]);
            let colour = if i % 4 == 0 { HOT_CORE } else { T4_CRIMSON };
            v.push(
                Instance::new(CAPSULE, pos, [0.75, 3.0 + (i % 5) as f32 * 2.0])
                    .rot(ang + age * (4.0 + (i % 6) as f32))
                    .fill(colour.a(f))
                    .flags(ADDITIVE),
            );
        }
    }
    // The Megalith white-out (§4.3): a ramp, not a flash.
    let megalith = ctx
        .scene
        .boss
        .as_ref()
        .is_some_and(|b| b.kind == BossKind::Megalith)
        || ctx.scene.state == ViewState::Victory;
    if megalith {
        let cap = if reduced { 0.3 } else { 0.6 };
        let w = if age < 1.5 {
            age / 1.5
        } else if age < 2.0 {
            1.0
        } else {
            (1.0 - (age - 2.0) / 0.8).max(0.0)
        };
        if w > 0.0 {
            v.push(veil(cap * w));
        }
    }
    v
}

/// Screen shake (§4.5): the max of the live sources, A·(1 − t/d)², along
/// seeded 30 Hz value noise keyed by the source's start tick.
pub fn shake_offset(ctx: &Ctx) -> [f32; 2] {
    if ctx.reduced() {
        return [0.0, 0.0];
    }
    let mut best = (0.0f32, 0u64, 0.0f32);
    let mut chain = false;
    for l in ctx.log {
        let age = ctx.age(l.tick);
        let (a, d) = match &l.event {
            SceneEvent::MegablastFired { .. } => (6.0, 0.35),
            SceneEvent::BossDefeated { .. } => (6.0, 0.5),
            SceneEvent::PlayerDied { .. } => (5.0, 0.3),
            SceneEvent::PlayerHit { .. } => (4.0, 0.2),
            SceneEvent::BossPhaseChanged { .. } => (3.0, 0.25),
            SceneEvent::EnemyDied {
                kind: EnemyKind::Bulwark,
                ..
            }
            | SceneEvent::BossPartDestroyed { .. } => (2.0, 0.2),
            SceneEvent::BossExplosion { .. } => {
                chain |= age < 0.5;
                (2.0, 0.2)
            }
            _ => continue,
        };
        if age < d {
            let f = 1.0 - age / d;
            let amp = a * f * f;
            if amp > best.0 {
                best = (amp, l.tick, age);
            }
        }
    }
    if chain && best.0 < 2.0 {
        best = (2.0, 0, ctx.world_time);
    }
    if best.0 <= 0.0 {
        return [0.0, 0.0];
    }
    let (amp, seed, t) = best;
    [
        amp * (2.0 * value_noise(t, 30.0, seed ^ 0x5A) - 1.0),
        amp * (2.0 * value_noise(t, 30.0, seed ^ 0xA5) - 1.0),
    ]
}

/// Applies the shake after every layer is built: 1× to L3–L10b, 0.5× to
/// the first `bg_l2` instances of L2 and all of L0–L1, none to the HUD,
/// the rest of L2 and text.
pub fn apply_shake(ctx: &Ctx, sink: &mut InstanceSink, bg_l2: usize) {
    let [dx, dy] = shake_offset(ctx);
    if dx == 0.0 && dy == 0.0 {
        return;
    }
    let shift = |insts: &mut [Instance], k: f32| {
        for i in insts {
            i.center[0] += dx * k;
            i.center[1] += dy * k;
        }
    };
    for l in [Layer::L0, Layer::L1] {
        shift(sink.layer_mut(l), 0.5);
    }
    let l2 = sink.layer_mut(Layer::L2);
    let n = bg_l2.min(l2.len());
    shift(&mut l2[..n], 0.5);
    for l in [
        Layer::L3,
        Layer::L4,
        Layer::L5,
        Layer::L6,
        Layer::L7,
        Layer::L8,
        Layer::L9,
        Layer::L10,
        Layer::L10b,
    ] {
        shift(sink.layer_mut(l), 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::frame::{build_frame, FrameInput, FrameState, PrevFrame};

    #[test]
    fn five_requests_in_a_second_play_at_most_three_flashes() {
        let t = [0.0, 0.1, 0.4, 0.8, 0.95];
        let plays = limit_flashes(&t);
        let own = plays
            .iter()
            .enumerate()
            .filter(|(i, p)| **p == Some(*i))
            .count();
        assert!(own <= 3, "{plays:?}");
        assert_eq!(plays[1], Some(0), "a request 0.1 s later merges");
        // Spread out, every request plays.
        let plays = limit_flashes(&[0.0, 0.5, 1.0, 1.5, 2.0]);
        assert!(plays.iter().enumerate().all(|(i, p)| *p == Some(i)));
    }

    fn frame_at(
        scene: &SceneView,
        events: &[(u64, SceneEvent)],
        effects: EffectsLevel,
    ) -> crate::render::frame::FrameData {
        let input = FrameInput {
            scene,
            prev: PrevFrame::of(scene),
            alpha: 1.0,
            ui_dt: 0.0,
            events,
            effects,
        };
        let mut st = FrameState::default();
        st.advance(&input);
        build_frame(
            &FrameInput {
                events: &[],
                ..input
            },
            &st,
            [600, 800],
        )
    }

    /// Peak additive white over the field from big (≥ 1%) L8 elements.
    fn big_white(data: &crate::render::frame::FrameData) -> f32 {
        let r = data.range(Layer::L8, Layer::L8);
        data.instances[r.start as usize..r.end as usize]
            .iter()
            .filter(|i| clipped_area(i) >= 4800.0 && i.id() != ARC)
            .map(|i| i.c2.alpha() * i.c2.luminance())
            .fold(0.0, f32::max)
    }

    #[test]
    fn limited_flashes_never_exceed_the_peak_including_death_l_and_hits() {
        let evs: Vec<(u64, SceneEvent)> = vec![
            (
                100,
                SceneEvent::BossPartDestroyed {
                    part: 1,
                    x: 200.0,
                    y: 200.0,
                },
            ),
            (
                106,
                SceneEvent::PlayerHit {
                    x: 300.0,
                    y: 700.0,
                    hull_left: 2,
                },
            ),
            (
                130,
                SceneEvent::BossExplosion {
                    x: 300.0,
                    y: 200.0,
                    large: true,
                },
            ),
            (160, SceneEvent::MegablastFired { x: 300.0, y: 600.0 }),
            (200, SceneEvent::BossDefeated { x: 300.0, y: 200.0 }),
        ];
        let mut flashes = 0;
        let mut prev = 0.0;
        for tick in 100..260u64 {
            let scene = SceneView {
                world_ticks: tick,
                ..Default::default()
            };
            let live: Vec<_> = evs.iter().filter(|e| e.0 <= tick).cloned().collect();
            let w = big_white(&frame_at(&scene, &live, EffectsLevel::Full));
            assert!(w <= FLASH_PEAK + 1e-3, "tick {tick}: {w}");
            if w > prev + 0.05 {
                flashes += 1;
            }
            prev = w;
            let r = big_white(&frame_at(&scene, &live, EffectsLevel::Reduced));
            assert!(r <= FLASH_PEAK_REDUCED + 1e-3, "reduced tick {tick}: {r}");
        }
        assert!(flashes <= 3 + 1, "{flashes} flash onsets in 1.3 s");
    }

    /// No element ≥ 1% of the field oscillates faster than 3 Hz: the big
    /// additive light, sampled at 120 Hz through a defeat chain, has at
    /// most 3 rises per second.
    #[test]
    fn big_elements_do_not_oscillate_above_3_hz() {
        let mut evs = Vec::new();
        for k in 0..12u64 {
            evs.push((
                100 + k * 10,
                SceneEvent::BossExplosion {
                    x: 300.0,
                    y: 200.0,
                    large: k % 3 == 0,
                },
            ));
        }
        evs.push((230, SceneEvent::BossDefeated { x: 300.0, y: 200.0 }));
        let mut rises = 0;
        let mut prev = 0.0;
        let mut rising = false;
        for tick in 100..340u64 {
            let scene = SceneView {
                world_ticks: tick,
                ..Default::default()
            };
            let live: Vec<_> = evs.iter().filter(|e| e.0 <= tick).cloned().collect();
            let w = big_white(&frame_at(&scene, &live, EffectsLevel::Full));
            if w > prev + 1e-4 && !rising {
                rises += 1;
                rising = true;
            } else if w < prev - 1e-4 {
                rising = false;
            }
            prev = w;
        }
        assert!(rises as f32 / 2.0 <= 3.0, "{rises} rises in 2 s");
    }

    #[test]
    fn fx_freeze_with_world_time_and_are_seeded() {
        let scene = SceneView {
            world_ticks: 110,
            seed: 9,
            ..Default::default()
        };
        let evs = vec![(
            100,
            SceneEvent::EnemyDied {
                id: 1,
                kind: EnemyKind::Bulwark,
                x: 300.0,
                y: 300.0,
                by_megablast: false,
                facing: 0.0,
            },
        )];
        let input = FrameInput {
            scene: &scene,
            prev: PrevFrame::of(&scene),
            alpha: 1.0,
            ui_dt: 0.0,
            events: &evs,
            effects: EffectsLevel::Full,
        };
        let mut st = FrameState::default();
        st.advance(&input);
        let a = build_frame(
            &FrameInput {
                events: &[],
                ..input
            },
            &st,
            [600, 800],
        );
        st.ui_time += 5.0; // a paused second: UI time moves, world time does not
        let b = build_frame(
            &FrameInput {
                events: &[],
                ..input
            },
            &st,
            [600, 800],
        );
        let r = a.range(Layer::L8, Layer::L8);
        assert!(r.end > r.start);
        assert_eq!(
            &a.instances[r.start as usize..r.end as usize],
            &b.instances[r.start as usize..r.end as usize]
        );
    }

    #[test]
    fn end_screens_hide_the_ship_its_shots_and_cancel_rings() {
        let shot = ShotView {
            weapon: Weapon::Cannon,
            x: 300.0,
            y: 500.0,
            vx: 0.0,
            vy: -900.0,
            radius: 3.0,
            focus: false,
            tier: 1,
        };
        let cancel = vec![(
            110,
            SceneEvent::BulletsCancelled {
                positions: vec![(200.0, 300.0, BulletKind::Orb); 20],
                pays: false,
            },
        )];
        for state in [ViewState::GameOver, ViewState::Victory] {
            let busy = SceneView {
                state,
                world_ticks: 110,
                player_shots: vec![shot; 8],
                ..Default::default()
            };
            let mut bare = busy.clone();
            bare.player_shots.clear();
            bare.player.alive = false;
            bare.player.x = 50.0;
            bare.player.prev_x = 50.0;
            let a = frame_at(&busy, &cancel, EffectsLevel::Reduced);
            let b = frame_at(&bare, &[], EffectsLevel::Reduced);
            assert_eq!(a.bytes(), b.bytes(), "{state:?}");
            // The same scene while playing does draw them.
            let playing = SceneView {
                state: ViewState::Playing,
                ..busy.clone()
            };
            let c = frame_at(&playing, &cancel, EffectsLevel::Reduced);
            assert!(c.instances.len() > a.instances.len(), "{state:?}");
        }
    }

    #[test]
    fn reduced_has_no_shake() {
        let scene = SceneView {
            world_ticks: 101,
            ..Default::default()
        };
        let evs = vec![(100, SceneEvent::MegablastFired { x: 300.0, y: 600.0 })];
        let full = frame_at(&scene, &evs, EffectsLevel::Full);
        let reduced = frame_at(&scene, &evs, EffectsLevel::Reduced);
        let ship = |d: &crate::render::frame::FrameData| {
            d.instances[d.range(Layer::L10b, Layer::L10b).start as usize].center
        };
        assert_ne!(ship(&full), [300.0, 700.0]);
        assert_eq!(ship(&reduced), [300.0, 700.0]);
    }
}
