//! Gameplay entities (ART_DIRECTION §3): ship, shots, enemies, pickups,
//! bullets, reticle, on layers L3-L10b.

use super::frame::Ctx;
use super::layers::{InstanceSink, Layer};
use super::palette::*;
use super::scene::ViewState;
use super::shapes::*;

pub fn build(ctx: &Ctx, sink: &mut InstanceSink) {
    let s = ctx.scene;
    if matches!(
        s.state,
        ViewState::Title | ViewState::Shop | ViewState::SectorClear
    ) {
        return;
    }
    for shot in &s.player_shots {
        let pos = ctx.back_extrapolate([shot.x, shot.y], [shot.vx, shot.vy]);
        sink.push(
            Layer::L4,
            Instance::new(CAPSULE, pos, [1.75, 8.0])
                .rot(rot_from_velocity(shot.vx, shot.vy))
                .fill(YOU_CYAN.a(0.45))
                .flags(ADDITIVE),
        );
    }
    for e in &s.enemies {
        let pos = ctx.lerp_pos([e.prev_x, e.prev_y], [e.x, e.y]);
        sink.push(
            Layer::L5,
            Instance::new(TRIANGLE, pos, [11.0, 10.0])
                .rot(std::f32::consts::PI)
                .stroke(1.5, T1_AMBER.a(0.65))
                .fill(T1_AMBER.a(0.18)),
        );
    }
    for k in &s.pickups {
        let pos = ctx.lerp_pos([k.prev_x, k.prev_y], [k.x, k.y]);
        sink.push(
            Layer::L7,
            Instance::new(DIAMOND, pos, [4.0, 5.0])
                .stroke(1.0, GOLD_HI)
                .fill(GOLD.a(0.85)),
        );
    }
    let p = &s.player;
    let ship = ctx.lerp_pos([p.prev_x, p.prev_y], [p.x, p.y]);
    sink.push(
        Layer::L9,
        Instance::new(CHEVRON, ship, [14.0, 16.0])
            .param(7.0)
            .stroke(2.0, YOU_CYAN)
            .fill(YOU_DEEP.a(0.35)),
    );
    for b in &s.enemy_bullets {
        let pos = ctx.back_extrapolate([b.x, b.y], [b.vx, b.vy]);
        sink.push(
            Layer::L10,
            Instance::new(BULLET_ORB, pos, [4.5, 4.5])
                .stroke(1.5, BULLET_RING)
                .fill(BULLET_CORE)
                .param(0.5),
        );
    }
    sink.push(
        Layer::L10b,
        Instance::new(RETICLE, ship, [p.core_radius, p.core_radius])
            .stroke(0.0, YOU_HI)
            .fill(YOU_CORE),
    );
}
