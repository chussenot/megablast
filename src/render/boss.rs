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
