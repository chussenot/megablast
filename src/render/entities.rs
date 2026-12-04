//! Gameplay entities (ART_DIRECTION §3): ground (L3), shots (L4), enemies
//! (L5), telegraphs (L6), pickups (L7), the ship family (L9), bullets
//! (L10) and the reticle marker (L10b). Every animation is a closed-form
//! function of world time, entity age or an event stamp.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use super::frame::{hash01, value_noise, Ctx, DT};
use super::layers::{InstanceSink, Layer};
use super::palette::*;
use super::scene::*;
use super::shapes::*;

pub fn build(ctx: &Ctx, sink: &mut InstanceSink) {
    let s = ctx.scene;
    if matches!(
        s.state,
        ViewState::Title | ViewState::Shop | ViewState::SectorClear
    ) {
        return;
    }
    // The run is over: the frozen field stays as a backdrop, the ship and
    // its shots do not (they would sit on the rank badge and the text).
    let run_over = matches!(s.state, ViewState::GameOver | ViewState::Victory);
    if !run_over {
        shots(ctx, sink);
    }
    for e in &s.enemies {
        enemy(ctx, sink, e);
    }
    super::boss::build(ctx, sink);
    for w in &s.edge_warnings {
        edge_warning(ctx, sink, w);
    }
    for p in &s.telegraph_prims {
        telegraph_prim(sink, p);
    }
    if let Some(y) = s.collect_line_y {
        collection_line(ctx, sink, y);
    }
    for k in &s.pickups {
        pickup(ctx, sink, k);
    }
    if !run_over {
        player(ctx, sink);
    }
    bullets(ctx, sink);
}

/// Seconds since the newest logged event matching `f`, if any.
pub fn last_event_age(ctx: &Ctx, f: impl Fn(&SceneEvent) -> bool) -> Option<f32> {
    ctx.log
        .iter()
        .rev()
        .find(|l| f(&l.event))
        .map(|l| ctx.age(l.tick))
}

pub fn square_wave(t: f32, hz: f32) -> bool {
    (t * hz).fract() < 0.5
}

pub fn sine01(t: f32, hz: f32) -> f32 {
    0.5 + 0.5 * (t * hz * TAU).sin()
}

/// The magenta "charge" glyph (§3.2): a hollow ring converging from r 14
/// to r 4 over the telegraph, α 0.35 -> 0.7. Never filled, cored or keyed.
pub fn charge_glyph(sink: &mut InstanceSink, pos: [f32; 2], progress: f32) {
    let p = progress.clamp(0.0, 1.0);
    let r = 14.0 - 10.0 * p;
    sink.push(
        Layer::L6,
        Instance::new(CIRCLE, pos, [r, r]).stroke(1.5, BULLET_RING.a(0.35 + 0.35 * p)),
    );
}

// ---------------------------------------------------------------- shots

fn shots(ctx: &Ctx, sink: &mut InstanceSink) {
    for shot in &ctx.scene.player_shots {
        let pos = ctx.back_extrapolate([shot.x, shot.y], [shot.vx, shot.vy]);
        let rot = rot_from_velocity(shot.vx, shot.vy);
        let len = if shot.focus { 1.4 } else { 1.0 };
        let body = |r: f32, h: f32, a: f32, glow: (f32, f32)| {
            let base = Instance::new(CAPSULE, pos, [r, h * len]).rot(rot);
            if shot.focus {
                // α 0.38, not 0.40: 0.40 composites to L 0.356, over the
                // step-3 L4 gate (p99 ≤ 0.35).
                base.fill(YOU_HI.a(0.38))
                    .stroke(0.0, YOU_CYAN)
                    .glow(3.0, 0.25)
                    .flags(ADDITIVE)
            } else {
                base.fill(YOU_CYAN.a(a))
                    .glow(glow.0, glow.1)
                    .flags(ADDITIVE | GLOW_FROM_FILL)
            }
        };
        let inst = match shot.weapon {
            Weapon::Cannon if shot.tier >= 3 => body(2.0, 9.0, 0.45, (3.0, 0.3)),
            Weapon::Cannon => body(1.75, 8.0, 0.45, (3.0, 0.25)),
            Weapon::Tail => body(1.5, 7.0, 0.45, (3.0, 0.25)),
            Weapon::Drone => body(1.25, 5.0, 0.40, (2.0, 0.25)),
            Weapon::Wing => Instance::new(CHEVRON, pos, [4.0, 5.0])
                .rot(rot)
                .param(2.0)
                // α 0.5, not §3.3's 0.6: on an 8×10 px chevron the stroke,
                // fill and glow composite to L 0.38 at 0.6, over the step-3
                // L4 gate (p99 ≤ 0.35) and C6 (≤ 0.36).
                .stroke(1.5, if shot.focus { YOU_HI } else { YOU_CYAN }.a(0.5))
                .fill(YOU_CYAN.a(0.2))
                .glow(3.0, 0.25)
                .flags(ADDITIVE),
        };
        sink.push(Layer::L4, inst);
    }
    // Muzzle flashes: ShotFired{Cannon}, none in focus.
    if !ctx.scene.player.focus {
        for (age, e) in ctx.events() {
            if let SceneEvent::ShotFired {
                weapon: Weapon::Cannon,
                x,
                y,
            } = *e
            {
                if age < 0.05 {
                    sink.push(
                        Layer::L4,
                        Instance::new(TRIANGLE, [x, y - 4.0], [2.5, 4.0])
                            .fill(YOU_CYAN.a(0.45 * (1.0 - age / 0.05)))
                            .flags(ADDITIVE),
                    );
                }
            }
        }
    }
}

// -------------------------------------------------------------- enemies

/// Tier colour and outline α (§2.1, C5).
pub fn tier(kind: EnemyKind) -> (Srgba, f32) {
    match kind {
        EnemyKind::Mote => (T1_AMBER, 0.65),
        EnemyKind::Skiff | EnemyKind::Lancer | EnemyKind::Riser => (T2_ORANGE, 0.85),
        EnemyKind::Loom | EnemyKind::Bastion => {
            (T3_RED, if kind == EnemyKind::Bastion { 0.9 } else { 1.0 })
        }
        EnemyKind::Bulwark => (T3_RED, 1.0),
    }
}

/// S ≤ 24 px, M 25–80 px (§3.2).
pub fn is_small(kind: EnemyKind) -> bool {
    matches!(kind, EnemyKind::Mote | EnemyKind::Skiff | EnemyKind::Riser)
}

/// Hit-feedback lerp toward white from `EnemyDamaged` (§3.2): S 70% and
/// M 50% for 0.025 s.
fn enemy_hit_lerp(ctx: &Ctx, e: &EnemyView) -> f32 {
    let age = last_event_age(
        ctx,
        |ev| matches!(ev, SceneEvent::EnemyDamaged { id, .. } if *id == e.id),
    );
    match age {
        Some(a) if a < 0.025 => {
            if is_small(e.kind) {
                0.7
            } else {
                0.5
            }
        }
        _ => 0.0,
    }
}

/// The silhouette instances of an enemy kind at the origin (rot 0 = its
/// own "up"); the first one is the glowing silhouette.
pub fn silhouette(kind: EnemyKind) -> Vec<Instance> {
    let o = [0.0, 0.0];
    match kind {
        EnemyKind::Mote => vec![
            Instance::new(TRIANGLE, o, [11.0, 10.0]).rot(PI),
            Instance::new(TRIANGLE, o, [4.0, 4.0]).rot(PI),
        ],
        EnemyKind::Skiff => vec![
            Instance::new(TRIANGLE, o, [9.0, 13.0]),
            Instance::new(CAPSULE, [0.0, 17.0], [1.0, 4.0]),
        ],
        EnemyKind::Lancer => vec![
            Instance::new(TRIANGLE, o, [12.0, 15.0]),
            Instance::new(CAPSULE, [0.0, 1.0], [1.0, 9.0]),
        ],
        EnemyKind::Riser => vec![
            Instance::new(TRIANGLE, [0.0, -2.0], [13.0, 11.0]),
            Instance::new(CAPSULE, [0.0, 10.0], [1.0, 11.0]).rot(FRAC_PI_2),
        ],
        EnemyKind::Loom => {
            let mut v = vec![Instance::new(CIRCLE, o, [6.0, 6.0])];
            for k in 0..5 {
                let a = PI + (k as f32 - 2.0) * 0.45;
                let c = place(o, a, [0.0, -14.0]);
                v.push(Instance::new(CAPSULE, c, [3.5, 9.0]).rot(a));
            }
            v
        }
        EnemyKind::Bastion => vec![
            Instance::new(HEXAGON, o, [20.0, 20.0]),
            Instance::new(CIRCLE, o, [8.0, 8.0]),
            Instance::new(CAPSULE, [0.0, -10.0], [3.0, 10.0]),
        ],
        EnemyKind::Bulwark => {
            let mut v = vec![
                Instance::new(CHAMFER, o, [36.0, 32.0]).param(12.0),
                Instance::new(CIRCLE, o, [12.0, 12.0]),
            ];
            for (x, y) in [(-36.0, -12.0), (-36.0, 12.0), (36.0, -12.0), (36.0, 12.0)] {
                v.push(Instance::new(RECT, [x, y], [6.0, 2.0]));
            }
            v
        }
    }
}

fn enemy(ctx: &Ctx, sink: &mut InstanceSink, e: &EnemyView) {
    let pos = ctx.lerp_pos([e.prev_x, e.prev_y], [e.x, e.y]);
    let (colour, alpha) = tier(e.kind);
    let t = ctx.world_time;
    let phase = hash01(e.id as u64, 7) * TAU;
    let age_s = e.age as f32 * DT;
    let tel = e.telegraph;
    let progress = tel.map(|t| t.progress());

    // Orientation and idle motion (§3.4).
    let rot = match e.kind {
        EnemyKind::Mote => 0.1 * (t * TAU + phase).sin(),
        EnemyKind::Skiff => e.facing + 0.2 * (age_s * 2.0 + phase).sin(),
        EnemyKind::Lancer | EnemyKind::Bastion => e.facing,
        _ => 0.0,
    };
    let layer = if e.kind == EnemyKind::Bastion {
        Layer::L3
    } else {
        Layer::L5
    };

    // Damage states (§3.2) and hit feedback.
    let hp_frac = if e.max_hp > 0 {
        e.hp as f32 / e.max_hp as f32
    } else {
        1.0
    };
    let mut stroke_c = colour.a(alpha);
    let mut fill_a = if e.kind == EnemyKind::Loom {
        0.2
    } else if e.kind == EnemyKind::Bulwark {
        0.16
    } else {
        0.18
    };
    if hp_frac < 0.5 {
        fill_a *= 2.0;
        stroke_c = stroke_c.lerp(WHITE.a(stroke_c.alpha()), 0.25);
    }
    if hp_frac < 0.25 && !is_small(e.kind) {
        stroke_c = stroke_c.a(0.8 + 0.2 * sine01(t, 3.0));
    }
    let mut extra_stroke = 0.0;
    if tel.is_some() {
        stroke_c = stroke_c.a(1.0);
        extra_stroke = 1.0;
    }
    let hit = enemy_hit_lerp(ctx, e);
    if hit > 0.0 {
        stroke_c = stroke_c.lerp(WHITE.a(stroke_c.alpha()), hit);
    }
    let (stroke_w, glow_r, glow_i) = match e.kind {
        EnemyKind::Mote => (1.5, 3.0, 0.25),
        EnemyKind::Skiff | EnemyKind::Lancer | EnemyKind::Riser => (2.0, 4.0, 0.3),
        EnemyKind::Loom => (2.0, 5.0, 0.3),
        EnemyKind::Bastion => (2.0, 2.0, 0.2),
        EnemyKind::Bulwark => (2.5, 8.0, 0.25 + 0.1 * sine01(t, 0.3)),
    };
    let glow_i = glow_i * (1.0 - 0.4 * ctx.density);

    // Lancer dive afterimages.
    if e.kind == EnemyKind::Lancer {
        let v = [(e.x - e.prev_x) / DT, (e.y - e.prev_y) / DT];
        if v[0].abs() + v[1].abs() > 150.0 {
            for (k, a) in [(0.04, 0.3), (0.08, 0.15)] {
                let p = [pos[0] - v[0] * k, pos[1] - v[1] * k];
                sink.push(
                    layer,
                    Instance::new(TRIANGLE, p, [12.0, 15.0])
                        .rot(rot)
                        .stroke(2.0, colour.a(alpha * a)),
                );
            }
        }
    }

    let mut parts = silhouette(e.kind);
    // Loom petals breathe ±4° and spread open for a FanGhost.
    if e.kind == EnemyKind::Loom {
        let spread = if matches!(tel.map(|t| t.shape), Some(TelegraphShape::Fan { .. })) {
            0.45 + 0.25 * progress.unwrap_or(0.0)
        } else {
            0.45
        };
        let breathe = 0.07 * (t * TAU + phase).sin();
        for (k, petal) in parts.iter_mut().skip(1).enumerate() {
            let a = PI + (k as f32 - 2.0) * spread + breathe;
            petal.center = place([0.0, 0.0], a, [0.0, -14.0]);
            petal.rot = a;
        }
    }
    // Bulwark core swells for a Ring telegraph.
    if e.kind == EnemyKind::Bulwark {
        if let Some(TelegraphShape::Ring { .. }) = tel.map(|t| t.shape) {
            let r = 12.0 + 4.0 * progress.unwrap_or(0.0);
            parts[1].half = [r, r];
        }
    }
    for (i, mut part) in parts.into_iter().enumerate() {
        part.center = place(pos, rot, part.center);
        part.rot += rot;
        // Bastion barrel tracks its aim independently of the hull.
        if e.kind == EnemyKind::Bastion && i == 2 {
            part.center = place(pos, e.facing, [0.0, -10.0]);
            part.rot = e.facing;
        } else if e.kind == EnemyKind::Bastion {
            part.center = pos;
            part.rot = 0.0;
        }
        // Only the silhouette glows (§3.2).
        let glowing = i == 0;
        let mut inst = part
            .stroke(stroke_w + extra_stroke, stroke_c)
            .fill(colour.a(if i == 0 || e.kind == EnemyKind::Loom {
                fill_a
            } else {
                0.0
            }));
        if glowing {
            inst = inst.glow(glow_r, glow_i);
        }
        sink.push(layer, inst);
    }
    // Riser thruster flicker.
    if e.kind == EnemyKind::Riser {
        let f = value_noise(t, 30.0, e.id as u64);
        sink.push(
            layer,
            Instance::new(
                CAPSULE,
                [pos[0], pos[1] + 16.0 + 2.0 * f],
                [1.5, 4.0 + 2.0 * f],
            )
            .fill(T1_AMBER.a(0.4))
            .flags(ADDITIVE),
        );
    }

    if let Some(tel) = tel {
        enemy_telegraph(ctx, sink, e, pos, rot, tel);
    }
}

/// Muzzle (charge-glyph) position for an enemy.
fn muzzle(e: &EnemyView, pos: [f32; 2], rot: f32) -> [f32; 2] {
    match e.kind {
        EnemyKind::Skiff | EnemyKind::Lancer => place(pos, rot, [0.0, -15.0]),
        EnemyKind::Bastion => place(pos, e.facing, [0.0, -22.0]),
        EnemyKind::Mote => place(pos, rot, [0.0, 10.0]),
        _ => pos,
    }
}

fn enemy_telegraph(
    ctx: &Ctx,
    sink: &mut InstanceSink,
    e: &EnemyView,
    pos: [f32; 2],
    rot: f32,
    tel: Telegraph,
) {
    let p = tel.progress();
    let m = muzzle(e, pos, rot);
    match tel.shape {
        TelegraphShape::AimLine { angle } => {
            let dir = [angle.sin(), -angle.cos()];
            let len = ray_to_edge(m, dir);
            let end = [m[0] + dir[0] * len, m[1] + dir[1] * len];
            sink.push(
                Layer::L6,
                capsule_between(m, end, 1.0)
                    .fill(BULLET_RING.a(0.22 + 0.23 * p))
                    .param(-ctx.world_time * 160.0)
                    .flags(DASHED),
            );
            // Edge ticks every 48 px at ±12 px: the lethal body width.
            let mut d = 48.0;
            while d < len {
                for side in [-12.0, 12.0] {
                    let c = place(m, angle, [side, -d]);
                    sink.push(
                        Layer::L6,
                        Instance::new(CAPSULE, c, [0.75, 3.0])
                            .rot(angle + FRAC_PI_2)
                            .fill(BULLET_RING.a(0.45)),
                    );
                }
                d += 48.0;
            }
        }
        TelegraphShape::Fan { angle, step, count } => {
            for k in 0..count {
                let a = angle + (k as f32 - (count as f32 - 1.0) * 0.5) * step;
                let end = place(m, a, [0.0, -60.0]);
                sink.push(
                    Layer::L6,
                    capsule_between(m, end, 0.5)
                        .fill(BULLET_RING.a(0.25 + 0.2 * p))
                        .flags(DASHED),
                );
            }
        }
        TelegraphShape::Ring { count, angle0 } => {
            for k in 0..count {
                let a = angle0 + k as f32 * TAU / count.max(1) as f32;
                sink.push(
                    Layer::L6,
                    Instance::new(CAPSULE, place(pos, a, [0.0, -40.0]), [0.75, 3.0])
                        .rot(a)
                        .fill(BULLET_RING.a(0.45)),
                );
            }
        }
        TelegraphShape::Flash if e.kind == EnemyKind::Skiff => {
            let tip = place(m, rot, [0.0, -8.0]);
            sink.push(
                Layer::L6,
                Instance::new(CAPSULE, tip, [0.75, 6.0])
                    .rot(rot)
                    .fill(BULLET_RING.a(0.45)),
            );
        }
        _ => {}
    }
    charge_glyph(sink, m, p);
}

/// Distance from `p` along unit `dir` to the playfield edge.
fn ray_to_edge(p: [f32; 2], dir: [f32; 2]) -> f32 {
    let tx = if dir[0] > 1e-6 {
        (600.0 - p[0]) / dir[0]
    } else if dir[0] < -1e-6 {
        -p[0] / dir[0]
    } else {
        f32::MAX
    };
    let ty = if dir[1] > 1e-6 {
        (800.0 - p[1]) / dir[1]
    } else if dir[1] < -1e-6 {
        -p[1] / dir[1]
    } else {
        f32::MAX
    };
    tx.min(ty).clamp(0.0, 1200.0)
}

fn edge_warning(ctx: &Ctx, sink: &mut InstanceSink, w: &EdgeWarning) {
    let (colour, _) = tier(w.kind);
    let (pos, inward) = match w.edge {
        Edge::Top => ([w.offset, 84.0], PI),
        Edge::Bottom => ([w.offset, 736.0], 0.0),
        Edge::Left => ([10.0, w.offset], FRAC_PI_2),
        Edge::Right => ([590.0, w.offset], -FRAC_PI_2),
    };
    let a = 0.4 + 0.6 * sine01(ctx.world_time, 3.0);
    sink.push(
        Layer::L6,
        Instance::new(TRIANGLE, pos, [8.0, 7.0])
            .rot(inward)
            .stroke(1.5, colour.a(a))
            .fill(colour.a(a * 0.5)),
    );
    let end = place(pos, inward, [0.0, -88.0]);
    let start = place(pos, inward, [0.0, -8.0]);
    sink.push(
        Layer::L6,
        capsule_between(start, end, 0.5)
            .fill(colour.a(0.3))
            .flags(DASHED),
    );
}

fn telegraph_prim(sink: &mut InstanceSink, p: &TelegraphPrim) {
    let a = 0.25 + 0.2 * p.progress.clamp(0.0, 1.0);
    let inst = match p.kind {
        PrimKind::Line => capsule_between(p.a, p.b, 0.75)
            .fill(BULLET_RING.a(a))
            .flags(DASHED),
        PrimKind::Tick => capsule_between(p.a, p.b, 0.75).fill(BULLET_RING.a(0.45)),
        PrimKind::Bracket => capsule_between(p.a, p.b, 1.0).fill(BULLET_RING.a(0.6)),
        PrimKind::Arc => {
            let r = ((p.b[0] - p.a[0]).powi(2) + (p.b[1] - p.a[1]).powi(2)).sqrt();
            Instance::new(ARC, p.a, [r, r])
                .param(0.6)
                .stroke(1.0, BULLET_RING.a(a))
        }
    };
    sink.push(Layer::L6, inst);
}

fn collection_line(ctx: &Ctx, sink: &mut InstanceSink, y: f32) {
    let lit = last_event_age(ctx, |e| matches!(e, SceneEvent::CollectLineTriggered))
        .is_some_and(|a| a < 0.2);
    let a = if lit { 0.6 } else { 0.3 };
    sink.push(
        Layer::L6,
        Instance::new(CAPSULE, [300.0, y], [0.5, 300.0])
            .rot(FRAC_PI_2)
            .fill(GOLD.a(a))
            .flags(DASHED),
    );
    for x in [8.0, 592.0] {
        sink.push(
            Layer::L6,
            Instance::new(DIAMOND, [x, y], [3.0, 3.0]).fill(GOLD.a(a)),
        );
    }
}

// -------------------------------------------------------------- pickups

fn pickup(ctx: &Ctx, sink: &mut InstanceSink, k: &PickupView) {
    let pos = ctx.lerp_pos([k.prev_x, k.prev_y], [k.x, k.y]);
    let t = ctx.world_time;
    let flip = |w: f32| w * (PI * t + hash01(k.id as u64, 3) * PI).cos().abs().max(0.55);
    if k.homing {
        let speed = (k.vx * k.vx + k.vy * k.vy).sqrt();
        if speed > 1.0 {
            let len = (speed * 0.03).min(18.0);
            let dir = [k.vx / speed, k.vy / speed];
            let tail = [pos[0] - dir[0] * len, pos[1] - dir[1] * len];
            sink.push(
                Layer::L7,
                capsule_between(tail, pos, 1.0)
                    .fill(GOLD.a(0.35))
                    .flags(ADDITIVE),
            );
        }
    }
    match k.kind {
        PickupKind::Chip1 => {
            sink.push(
                Layer::L7,
                Instance::new(DIAMOND, pos, [flip(4.0), 5.0])
                    .stroke(1.0, GOLD_HI)
                    .fill(GOLD.a(0.85))
                    .glow(3.0, 0.35)
                    .flags(GLOW_FROM_FILL),
            );
        }
        PickupKind::Chip5 => {
            sink.push(
                Layer::L7,
                Instance::new(DIAMOND, pos, [flip(6.0), 7.5])
                    .stroke(1.5, GOLD_HI)
                    .fill(GOLD.a(0.85))
                    .glow(4.0, 0.4)
                    .flags(GLOW_FROM_FILL),
            );
            sink.push(
                Layer::L7,
                Instance::new(GLINT, pos, [3.0, 3.0]).fill(GOLD_HI),
            );
            let sp = ((t + hash01(k.id as u64, 5) * 1.2) % 1.2) / 0.2;
            if sp < 1.0 {
                sink.push(
                    Layer::L7,
                    Instance::new(GLINT, pos, [6.0, 6.0])
                        .fill(GOLD_HI.a(1.0 - sp))
                        .flags(ADDITIVE),
                );
            }
        }
        PickupKind::Shard => {
            // Morph from the cancelled bullet's ring (§4.2) over 0.12 s.
            let m = (k.age as f32 * DT / 0.12).clamp(0.0, 1.0);
            if k.from.is_some() && m < 1.0 {
                let r = 4.5 * (1.0 - m);
                sink.push(
                    Layer::L7,
                    Instance::new(CIRCLE, pos, [r, r]).stroke(1.5, BULLET_RING.a(1.0 - m)),
                );
            }
            sink.push(
                Layer::L7,
                Instance::new(DIAMOND, pos, [3.0 * m.max(0.3), 3.5 * m.max(0.3)])
                    .stroke(1.0, GOLD_HI.a(m))
                    .fill(GOLD.a(0.85 * m))
                    .glow(3.0, 0.35)
                    .flags(GLOW_FROM_FILL),
            );
        }
        PickupKind::PowerCore => {
            let blink = if k.ticks_left < 360 && !square_wave(t, 4.0) {
                0.4
            } else {
                1.0
            };
            sink.push(
                Layer::L7,
                Instance::new(HEXAGON, pos, [10.0, 10.0])
                    .stroke(2.0, POWER.a(blink))
                    .fill(POWER.a(0.1 * blink))
                    .glow(8.0, 0.6),
            );
            let pulse = 0.6 + 0.4 * sine01(t, 1.5);
            sink.push(
                Layer::L7,
                Instance::new(CIRCLE, pos, [4.0, 4.0]).fill(YOU_CYAN.a(pulse * blink)),
            );
            for i in 0..3 {
                let a = t * 2.0 + i as f32 * TAU / 3.0;
                sink.push(
                    Layer::L7,
                    Instance::new(TRIANGLE, place(pos, a, [0.0, -16.0]), [2.5, 3.0])
                        .rot(a)
                        .fill(POWER.a(0.8 * blink)),
                );
            }
        }
    }
}

// --------------------------------------------------------------- player

fn player(ctx: &Ctx, sink: &mut InstanceSink) {
    let s = ctx.scene;
    let p = &s.player;
    let ship = ctx.lerp_pos([p.prev_x, p.prev_y], [p.x, p.y]);
    let t = ctx.world_time;

    // Drones and tethers.
    for (i, d) in s.drones.iter().enumerate() {
        if d.wrecked {
            continue;
        }
        let pos = ctx.lerp_pos([d.prev_x, d.prev_y], [d.x, d.y]);
        sink.push(
            Layer::L9,
            capsule_between(ship, pos, 0.5).fill(YOU_CYAN.a(0.08)),
        );
        let fill = [0.06, 0.14, 0.22, 0.30][d.integrity.clamp(1, 4) as usize - 1];
        let mut stroke = YOU_CYAN;
        if d.integrity == 1 {
            stroke = stroke.a(0.7 + 0.3 * sine01(t, 3.0));
        }
        let hit = last_event_age(
            ctx,
            |e| matches!(e, SceneEvent::DroneHit { idx } if *idx as usize == i),
        );
        if hit.is_some_and(|a| a < 0.05) {
            stroke = stroke.lerp(YOU_HI.a(stroke.alpha()), 0.6);
        }
        sink.push(
            Layer::L9,
            Instance::new(CHEVRON, pos, [7.0, 8.0])
                .param(3.5)
                .stroke(1.5, stroke)
                .fill(YOU_DEEP.a(fill))
                .glow(5.0, 0.35),
        );
    }

    if p.alive {
        let b = p.bank_ticks as f32 / 10.0;
        let mut body_a = 1.0;
        let mut outline = if p.focus { YOU_HI } else { YOU_CYAN };
        match (p.invuln > 0).then_some(p.invuln_cause).flatten() {
            Some(InvulnCause::Hit) => {
                body_a = if ctx.reduced() {
                    0.5
                } else if square_wave(t, 7.5) {
                    1.0
                } else {
                    0.45
                };
            }
            Some(InvulnCause::Respawn) => {
                body_a = 0.6;
                let seg = Instance::new(ARC, ship, [24.0, 24.0]).stroke(1.0, YOU_CYAN.a(0.35));
                for k in 0..8 {
                    sink.push(
                        Layer::L9,
                        seg.rot(k as f32 * TAU / 8.0).param(TAU / 8.0 * 0.55),
                    );
                }
            }
            Some(InvulnCause::Megablast) => outline = outline.lerp(POWER, 0.6),
            _ => {}
        }
        if last_event_age(ctx, |e| matches!(e, SceneEvent::PlayerHit { .. }))
            .is_some_and(|a| a < 0.02)
        {
            outline = outline.lerp(WHITE, 0.7);
        }
        // Engine.
        let mut len = 6.0 + 2.0 * value_noise(t, 30.0, 11);
        if p.hull == 1 {
            len *= 0.6 + 0.8 * value_noise(t, 30.0, 12);
        }
        if p.focus {
            len *= 0.7;
        }
        if p.fly_in {
            len *= 1.6;
        }
        sink.push(
            Layer::L9,
            Instance::new(CAPSULE, [ship[0], ship[1] + 15.0 + len], [2.0, len])
                .fill(YOU_CYAN.a(0.6 * body_a))
                .flags(ADDITIVE),
        );
        sink.push(
            Layer::L9,
            Instance::new(CHEVRON, ship, [14.0 * (1.0 - 0.14 * b.abs()), 16.0])
                .param(7.0)
                .stroke(2.0, outline.a(body_a))
                .fill(YOU_DEEP.a(0.35 * body_a))
                .glow(8.0, 0.45),
        );
        sink.push(
            Layer::L9,
            Instance::new(CAPSULE, [ship[0] + 1.5 * b, ship[1] - 4.0], [0.75, 7.0])
                .fill(YOU_HI.a(0.9 * body_a)),
        );
        // Hull damage sparks from a wing (§3.3).
        let period = match p.hull {
            2 => Some(0.7),
            1 => Some(0.3),
            _ => None,
        };
        if let Some(period) = period {
            let k = (t / period).floor();
            let f = (t - k * period) / 0.15;
            if f < 1.0 {
                let side = if hash01(k as u64, 13) < 0.5 {
                    -1.0
                } else {
                    1.0
                };
                let c = [ship[0] + side * (11.0 + 8.0 * f), ship[1] + 10.0 - 6.0 * f];
                sink.push(
                    Layer::L9,
                    Instance::new(CAPSULE, c, [0.6, 2.5])
                        .rot(side * 0.9)
                        .fill(YOU_HI.a(1.0 - f))
                        .flags(ADDITIVE),
                );
            }
        }
        graze_ring(ctx, sink, ship);
    }

    // Reticle glow on L9; the crisp marker on L10b (above bullets).
    let lingering = !p.alive
        && last_event_age(ctx, |e| matches!(e, SceneEvent::PlayerDied { .. }))
            .is_some_and(|a| a < 0.3);
    if p.alive || lingering {
        sink.push(
            Layer::L9,
            Instance::new(CIRCLE, ship, [p.core_radius, p.core_radius])
                .stroke(0.0, YOU_CYAN)
                .glow(6.0, 0.5)
                .flags(GLOW_ONLY),
        );
        sink.push(
            Layer::L10b,
            Instance::new(RETICLE, ship, [p.core_radius, p.core_radius])
                .stroke(0.0, YOU_HI)
                .fill(YOU_CORE),
        );
    }
}

/// Graze ring and Megablast stock arcs (§3.3).
fn graze_ring(ctx: &Ctx, sink: &mut InstanceSink, ship: [f32; 2]) {
    let s = ctx.scene;
    let focus = s.player.focus;
    let spin = if focus && !ctx.reduced() {
        ctx.world_time * 0.5
    } else {
        0.0
    };
    let graze = ctx.log.iter().rev().find_map(|l| match l.event {
        SceneEvent::Graze { x, y } if ctx.age(l.tick) < 0.1 => Some((x, y)),
        _ => None,
    });
    let lit = graze.map(|(x, y)| {
        let a = (x - ship[0]).atan2(-(y - ship[1])) - spin + FRAC_PI_4;
        (a.rem_euclid(TAU) / FRAC_PI_2) as usize % 4
    });
    let stocks = s.megablast.stocks as usize;
    for k in 0..4 {
        let colour = if k < stocks {
            POWER.a(if focus { 0.6 } else { 0.45 })
        } else if lit == Some(k) {
            YOU_HI.a(0.8)
        } else {
            YOU_FOCUS.a(if focus { 0.5 } else { 0.15 })
        };
        sink.push(
            Layer::L9,
            Instance::new(ARC, ship, [20.0, 20.0])
                .rot(-FRAC_PI_4 + k as f32 * FRAC_PI_2 + spin)
                .param(PI / 3.0)
                .stroke(1.0, colour),
        );
    }
}

// -------------------------------------------------------------- bullets

/// Visual radius, half-size, core ratio, keyline, glow (r, i) per kind (§3.6).
pub fn bullet_style(kind: BulletKind) -> ([f32; 2], f32, f32, (f32, f32)) {
    match kind {
        BulletKind::Pellet => ([4.5, 4.5], 0.5, 1.5, (3.0, 0.25)),
        BulletKind::Needle => ([3.0, 7.0], 0.35, 1.5, (2.0, 0.25)),
        BulletKind::Orb => ([7.5, 7.5], 0.45, 1.5, (4.0, 0.25)),
        BulletKind::Heavy => ([13.0, 13.0], 0.35, 2.0, (5.0, 0.3)),
    }
}

fn bullet_instance(ctx: &Ctx, b: &BulletView) -> Instance {
    let pos = ctx.back_extrapolate([b.x, b.y], [b.vx, b.vy]);
    let (half, core, key, glow) = bullet_style(b.kind);
    let grow = 0.5 + 0.5 * (b.age as f32 * DT / 0.06).clamp(0.0, 1.0);
    let shape = if b.kind == BulletKind::Needle {
        BULLET_RICE
    } else {
        BULLET_ORB
    };
    Instance::new(shape, pos, [half[0] * grow, half[1] * grow])
        .rot(if b.kind == BulletKind::Needle {
            rot_from_velocity(b.vx, b.vy)
        } else {
            0.0
        })
        .stroke(key, BULLET_RING)
        .fill(BULLET_CORE)
        .param(core)
        .glow(glow.0, glow.1 * (1.0 - 0.6 * ctx.density))
}

fn bullets(ctx: &Ctx, sink: &mut InstanceSink) {
    let s = ctx.scene;
    for beam in &s.beams {
        beam_instances(ctx, sink, beam);
    }
    for b in &s.enemy_bullets {
        sink.push(
            Layer::L10,
            bullet_instance(ctx, b).flags(GLOW_ONLY | ADDITIVE),
        );
    }
    for kind in [
        BulletKind::Heavy,
        BulletKind::Orb,
        BulletKind::Pellet,
        BulletKind::Needle,
    ] {
        for b in s.enemy_bullets.iter().filter(|b| b.kind == kind) {
            let mut inst = bullet_instance(ctx, b);
            inst.p[1] = 0.0;
            sink.push(Layer::L10, inst);
        }
    }
}

fn beam_instances(ctx: &Ctx, sink: &mut InstanceSink, b: &BeamView) {
    let dir = [b.angle.sin(), -b.angle.cos()];
    let center = [
        b.x0 + dir[0] * b.length * 0.5,
        b.y0 + dir[1] * b.length * 0.5,
    ];
    let p = b.ticks as f32 / b.duration.max(1) as f32;
    match b.state {
        BeamState::Telegraph => {
            let left = b.duration.saturating_sub(b.ticks) as f32 * DT;
            let solid = left < 0.15;
            sink.push(
                Layer::L6,
                Instance::new(RECT, center, [b.width * 0.5, b.length * 0.5])
                    .rot(b.angle)
                    .fill(BULLET_RING.a(0.06)),
            );
            for side in [-0.5, 0.5] {
                let c = place(center, b.angle, [side * b.width, 0.0]);
                let line =
                    Instance::new(CAPSULE, c, [if solid { 1.0 } else { 0.5 }, b.length * 0.5])
                        .rot(b.angle)
                        .fill(BULLET_RING.a(if solid { 0.6 } else { 0.3 }));
                sink.push(Layer::L6, if solid { line } else { line.flags(DASHED) });
            }
            if b.kind == BeamKind::Pillar {
                for side in [-1.0, 1.0] {
                    let c = place(center, b.angle, [side * (b.width * 0.5 + 10.0), 0.0]);
                    sink.push(
                        Layer::L6,
                        Instance::new(TRIANGLE, c, [6.0, 5.0])
                            .rot(b.angle - side * FRAC_PI_2)
                            .fill(BULLET_RING.a(0.6)),
                    );
                }
            }
        }
        BeamState::Active | BeamState::Fading => {
            let w = if b.state == BeamState::Active {
                b.width * (b.ticks as f32 * DT / 0.06).clamp(0.0, 1.0)
            } else {
                b.width * (1.0 - p)
            };
            if w <= 0.5 {
                return;
            }
            let half = [w * 0.5, b.length * 0.5 + w * 0.5];
            let body = Instance::new(BULLET_RICE, center, half)
                .rot(b.angle)
                .stroke(2.0, BULLET_RING)
                .fill(BULLET_CORE)
                .param(1.0 / 3.0);
            sink.push(
                Layer::L10,
                body.glow(6.0, 0.3 * (1.0 - 0.6 * ctx.density))
                    .flags(GLOW_ONLY | ADDITIVE),
            );
            sink.push(Layer::L10, body);
        }
    }
}
