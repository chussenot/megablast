//! Sentinel and bosses (ART_DIRECTION §3.5): the part grammar. Core, Part
//! and Destroyed roles are drawn from the sim's colliders; the hull
//! silhouettes per boss land with step 8.

use std::f32::consts::TAU;

use super::entities::{charge_glyph, sine01};
use super::frame::Ctx;
use super::layers::{InstanceSink, Layer};
use super::palette::*;
use super::scene::*;
use super::shapes::*;

/// L-class "under fire" lerp (§3.2): a steady 25% toward white while hit
/// within the last 0.15 s, easing in over 0.05 s and out over 0.15 s.
fn under_fire(ctx: &Ctx, part: Option<u32>) -> f32 {
    let hits: Vec<f32> = ctx
        .log
        .iter()
        .filter(|l| matches!(l.event, SceneEvent::BossDamaged { part: p, .. } if p == part))
        .map(|l| ctx.age(l.tick))
        .collect();
    let Some(&newest) = hits.iter().min_by(|a, b| a.total_cmp(b)) else {
        return 0.0;
    };
    // Ease in from the first hit of the current burst.
    let burst_start = hits
        .iter()
        .copied()
        .filter(|&a| a < newest + 0.3)
        .fold(newest, f32::max);
    let ease_in = (burst_start / 0.05).clamp(0.0, 1.0);
    let ease_out = if newest < 0.15 {
        1.0
    } else {
        (1.0 - (newest - 0.15) / 0.15).clamp(0.0, 1.0)
    };
    0.25 * ease_in.min(ease_out)
}

pub fn build(ctx: &Ctx, sink: &mut InstanceSink) {
    let Some(b) = &ctx.scene.boss else {
        return;
    };
    let t = ctx.world_time;
    hull(ctx, sink, b);
    for part in &b.parts {
        let pos = ctx.lerp_pos([part.prev_x, part.prev_y], [part.x, part.y]);
        let r = part.radius;
        if !part.alive {
            sink.push(
                Layer::L5,
                Instance::new(HEXAGON, pos, [r, r]).stroke(2.0, DEAD.a(0.5)),
            );
            continue;
        }
        let fire = under_fire(ctx, Some(part.id)).max(if part.kind == PartKind::Core {
            under_fire(ctx, None)
        } else {
            0.0
        });
        match part.kind {
            PartKind::Core => {
                let inv = b.invulnerable;
                let ring = HOT_CORE.lerp(WHITE, fire);
                sink.push(
                    Layer::L5,
                    Instance::new(CIRCLE, pos, [r, r])
                        .stroke(3.0, T3_RED)
                        .glow(8.0, 0.45 * (1.0 - 0.4 * ctx.density))
                        .flags(GLOW_ONLY),
                );
                sink.push(
                    Layer::L5,
                    Instance::new(CIRCLE, pos, [r, r])
                        .stroke(3.0, ring)
                        .fill(HOT_CORE.a(if inv { 0.1 } else { 0.25 })),
                );
                let inner = if inv { 0.4 } else { 0.6 + 0.3 * sine01(t, 1.2) };
                sink.push(
                    Layer::L5,
                    Instance::new(CIRCLE, pos, [0.4 * r, 0.4 * r])
                        .fill(HOT_CORE.a(inner))
                        .glow(4.0, 0.3)
                        .flags(GLOW_FROM_FILL),
                );
                if inv {
                    sink.push(
                        Layer::L5,
                        Instance::new(HEXAGON, pos, [r + 8.0, r + 8.0])
                            .rot((t * 0.3) % TAU)
                            .stroke(1.5, WHITE.a(0.4)),
                    );
                }
            }
            PartKind::Emitter => {
                let tel = part.telegraph.or(b.telegraph);
                let outline = if tel.is_some() {
                    BULLET_RING.a(0.8)
                } else {
                    T3_RED.lerp(WHITE, fire)
                };
                sink.push(
                    Layer::L5,
                    Instance::new(HEXAGON, pos, [r, r])
                        .stroke(2.5, outline)
                        .fill(T3_RED.a(0.2))
                        .glow(6.0, 0.35 * (1.0 - 0.4 * ctx.density)),
                );
                if let Some(tel) = tel {
                    charge_glyph(sink, pos, tel.progress());
                }
            }
        }
    }
}

/// The decorative hull (§3.5): T4 stroke 2 at α 0.7, fill α 0.10, only
/// the outer silhouette glows. A phase change lerps it 50% toward white
/// once (0.1 s in, 0.4 s out); it never hit-flashes.
fn hull(ctx: &Ctx, sink: &mut InstanceSink, b: &BossView) {
    let c = ctx.lerp_pos([b.prev_x, b.prev_y], [b.x, b.y]);
    let t = ctx.world_time;
    let flash =
        super::entities::last_event_age(ctx, |e| matches!(e, SceneEvent::BossPhaseChanged { .. }))
            .map_or(0.0, |a| {
                if a < 0.1 {
                    a / 0.1
                } else {
                    (1.0 - (a - 0.1) / 0.4).max(0.0)
                }
            });
    let colour = T4_CRIMSON.a(0.7).lerp(WHITE.a(0.7), 0.5 * flash);
    let fade = b.entrance_progress.clamp(0.0, 1.0) * (1.0 - b.defeat_progress.clamp(0.0, 1.0));
    let glow = 0.2 * (1.0 - 0.4 * ctx.density);
    let at = |x: f32, y: f32| [c[0] + x, c[1] + y];
    let mut push = |inst: Instance, silhouette: bool| {
        let i = inst.stroke(2.0, colour).fill(T4_CRIMSON.a(0.10));
        let i = if silhouette {
            i.glow(6.0, glow)
        } else {
            i.fill(CLEAR)
        };
        sink.push(Layer::L5, i.fade(fade));
    };
    let p = b.phase;
    match b.kind {
        BossKind::Sentinel | BossKind::SentinelMk2 => {
            for s in [-1.0, 1.0] {
                push(
                    Instance::new(TRIANGLE, at(40.0 * s, 4.0), [22.0, 14.0]).rot(1.9 * s),
                    true,
                );
            }
            push(Instance::new(CHAMFER, c, [40.0, 30.0]).param(10.0), true);
            if b.kind == BossKind::SentinelMk2 {
                push(Instance::new(CHAMFER, c, [36.0, 26.0]).param(8.0), false);
            }
        }
        BossKind::Warden => {
            if p >= 2 {
                for s in [-1.0, 1.0] {
                    push(Instance::new(RECT, at(170.0 * s, 0.0), [110.0, 8.0]), true);
                }
            }
            push(Instance::new(CHAMFER, c, [70.0, 40.0]).param(16.0), true);
            push(Instance::new(ARC, c, [60.0, 60.0]).param(2.2), false);
            for k in 0..6 {
                let a = k as f32 * TAU / 6.0 + 0.2 * t;
                let open = if p >= 2 { 8.0 } else { 0.0 };
                push(
                    Instance::new(
                        TRIANGLE,
                        super::shapes::place(c, a, [0.0, -(38.0 + open)]),
                        [6.0, 9.0],
                    )
                    .rot(a + std::f32::consts::PI),
                    false,
                );
            }
        }
        BossKind::Crucible => {
            push(Instance::new(CHAMFER, c, [90.0, 60.0]).param(24.0), true);
            let lift = if p >= 2 { 40.0 } else { 0.0 };
            for k in 0..5 {
                push(
                    Instance::new(CAPSULE, at(-24.0 + 12.0 * k as f32, -lift), [3.0, 22.0]),
                    false,
                );
            }
            if p < 3 {
                for s in [-1.0, 1.0] {
                    push(
                        capsule_between(at(70.0 * s, 20.0), at(100.0 * s, 36.0), 4.0),
                        false,
                    );
                    push(
                        Instance::new(ARC, at(110.0 * s, 40.0), [24.0, 24.0])
                            .rot(std::f32::consts::PI)
                            .param(2.4),
                        false,
                    );
                }
            }
            for k in 0..4 {
                if p < 3 {
                    push(
                        Instance::new(RECT, at(-60.0 + 40.0 * k as f32, -66.0), [14.0, 4.0]),
                        false,
                    );
                }
            }
        }
        BossKind::Megalith => {
            push(Instance::new(HEXAGON, c, [120.0, 120.0]), true);
            push(
                Instance::new(CHAMFER, c, [70.0, 90.0])
                    .param(30.0)
                    .rot(-0.1 * t),
                false,
            );
            for k in 0..6 {
                let a = k as f32 * TAU / 6.0 + TAU / 12.0;
                push(
                    capsule_between(
                        super::shapes::place(c, a, [0.0, -44.0]),
                        super::shapes::place(c, a, [0.0, -100.0]),
                        1.0,
                    ),
                    false,
                );
            }
            if p >= 3 {
                for k in 0..7u64 {
                    let a = super::frame::hash01(k, 31) * TAU;
                    let r0 = 46.0 + super::frame::hash01(k, 32) * 30.0;
                    let r1 = r0 + 20.0 + super::frame::hash01(k, 33) * 30.0;
                    let bend = a + 0.3 * (super::frame::hash01(k, 34) - 0.5);
                    sink.push(
                        Layer::L5,
                        capsule_between(
                            super::shapes::place(c, a, [0.0, -r0]),
                            super::shapes::place(c, bend, [0.0, -r1]),
                            0.5,
                        )
                        .fill(HOT_CORE.a(0.8 * fade))
                        .glow(3.0, 0.3)
                        .flags(GLOW_FROM_FILL),
                    );
                }
            }
        }
    }
}
