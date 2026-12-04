//! Hand-built `SceneView`s for the snapshot tool and tests (ART_DIRECTION
//! §8 "Scenes"): every step is verified on these until the new sim lands.

use super::frame::{build_frame, FrameData, FrameInput, FrameState, PrevFrame};
use super::layers::LAYER_COUNT;
use super::palette::{self, Srgba};
use super::scene::*;
use super::shapes::*;

/// A ready-to-render scene: the view, its event history and the frame
/// parameters to draw it with.
#[derive(Debug, Clone)]
pub struct BuiltScene {
    pub scene: SceneView,
    pub prev: PrevFrame,
    /// Events, stamped with the world tick they happened on.
    pub events: Vec<(u64, SceneEvent)>,
    pub size: [u32; 2],
    pub effects: EffectsLevel,
    pub ui_time: f32,
    /// Debug quads drawn on top of everything (swatches, the gallery);
    /// they bypass the layer budgets.
    pub overlay: Vec<Instance>,
}

impl BuiltScene {
    fn new(scene: SceneView) -> Self {
        Self {
            prev: PrevFrame::of(&scene),
            scene,
            events: Vec::new(),
            size: [600, 800],
            effects: EffectsLevel::Full,
            ui_time: 10.0,
            overlay: Vec::new(),
        }
    }

    pub fn input(&self) -> FrameInput<'_> {
        FrameInput {
            scene: &self.scene,
            prev: self.prev,
            alpha: 1.0,
            ui_dt: 0.0,
            events: &[],
            effects: self.effects,
        }
    }

    /// The frame for this scene at its own size, overlay included.
    pub fn frame(&self) -> FrameData {
        self.frame_at(self.size)
    }

    pub fn frame_at(&self, size: [u32; 2]) -> FrameData {
        let mut data = build_frame(&self.input(), &self.state(), size);
        data.instances.extend_from_slice(&self.overlay);
        data.starts[LAYER_COUNT] += self.overlay.len() as u32;
        data
    }

    /// The renderer-held state after replaying the scene's events.
    pub fn state(&self) -> FrameState {
        let mut st = FrameState::default();
        let input = FrameInput {
            events: &self.events,
            ..self.input()
        };
        st.advance(&input);
        st.ui_time = self.ui_time;
        for l in &mut st.log {
            l.ui = self.ui_time;
        }
        st
    }
}

pub const NAMES: &[&str] = &[
    "swatches",
    "gallery",
    "showcase",
    "boss_overload_focus",
    "focus_graze",
    "stress",
];

pub fn build(name: &str) -> Option<BuiltScene> {
    Some(match name {
        "swatches" => swatches(),
        "gallery" => gallery(),
        "boss_overload_focus" => boss_overload_focus(),
        "focus_graze" => focus_graze(),
        "showcase" => showcase(),
        "stress" => stress(),
        _ => return None,
    })
}

/// A small deterministic hash for scene layouts (no `rand`).
pub fn hash01(i: u32, salt: u32) -> f32 {
    let mut x = (i as u64) << 32 | salt as u64;
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x >> 40) as f32 / (1u64 << 24) as f32
}

fn bullet(kind: BulletKind, x: f32, y: f32, angle: f32, speed: f32) -> BulletView {
    let radius = match kind {
        BulletKind::Pellet => 3.0,
        BulletKind::Needle => 2.5,
        BulletKind::Orb => 5.0,
        BulletKind::Heavy => 9.0,
    };
    BulletView {
        kind,
        x,
        y,
        vx: angle.sin() * speed,
        vy: -angle.cos() * speed,
        radius,
        grazed: false,
        age: 60,
    }
}

fn base(world_ticks: u64) -> SceneView {
    SceneView {
        world_ticks,
        state_ticks: world_ticks as u32,
        score: 1_234_560,
        high_score: 9_000_000,
        credits: 1_250,
        ..Default::default()
    }
}

fn enemy(id: u32, kind: EnemyKind, x: f32, y: f32) -> EnemyView {
    EnemyView {
        id,
        kind,
        x,
        y,
        prev_x: x,
        prev_y: y,
        radius: 12.0,
        hp: 10,
        max_hp: 10,
        facing: std::f32::consts::PI,
        age: 300,
        telegraph: None,
    }
}

fn pickup(id: u32, kind: PickupKind, x: f32, y: f32) -> PickupView {
    PickupView {
        id,
        kind,
        x,
        y,
        prev_x: x,
        prev_y: y,
        vx: 0.0,
        vy: 0.0,
        value: 1,
        homing: false,
        ticks_left: 900,
        age: 120,
        from: None,
    }
}

fn shot(weapon: Weapon, x: f32, y: f32, focus: bool) -> ShotView {
    ShotView {
        weapon,
        x,
        y,
        vx: 0.0,
        vy: -900.0,
        radius: 3.0,
        focus,
        tier: 2,
    }
}

/// Every entity kind plus 160 bullets of all kinds, bullets kept apart
/// from each other and from the entities so centre pixels are testable.
fn showcase() -> BuiltScene {
    let mut s = base(600);
    let kinds = [
        EnemyKind::Mote,
        EnemyKind::Skiff,
        EnemyKind::Lancer,
        EnemyKind::Riser,
        EnemyKind::Loom,
        EnemyKind::Bastion,
        EnemyKind::Bulwark,
    ];
    for (i, k) in kinds.into_iter().enumerate() {
        s.enemies
            .push(enemy(i as u32, k, 50.0 + i as f32 * 83.0, 110.0));
    }
    s.pickups = vec![
        pickup(0, PickupKind::Chip1, 120.0, 600.0),
        pickup(1, PickupKind::Chip5, 160.0, 600.0),
        pickup(2, PickupKind::Shard, 200.0, 600.0),
        pickup(3, PickupKind::PowerCore, 460.0, 600.0),
    ];
    for i in 0..4 {
        s.player_shots.push(shot(
            Weapon::Cannon,
            292.0 + i as f32 * 5.0,
            620.0 - i as f32 * 40.0,
            false,
        ));
    }
    s.player_shots.push(shot(Weapon::Wing, 250.0, 640.0, false));
    s.player_shots.push(shot(Weapon::Tail, 300.0, 760.0, false));
    s.player_shots
        .push(shot(Weapon::Drone, 340.0, 640.0, false));
    s.drones = vec![DroneView {
        x: 250.0,
        y: 720.0,
        prev_x: 250.0,
        prev_y: 720.0,
        integrity: 3,
        max_integrity: 4,
        wrecked: false,
        shielding: false,
    }];
    s.megablast.stocks = 1;
    s.megablast.capacity = 2;
    // 160 bullets on a jittered grid in y 170-540: no overlaps.
    let kinds = [
        BulletKind::Pellet,
        BulletKind::Needle,
        BulletKind::Orb,
        BulletKind::Heavy,
    ];
    for i in 0..160u32 {
        let (col, row) = (i % 16, i / 16);
        let kind = kinds[((i * 7 + row) % 4) as usize];
        let x = 22.0 + col as f32 * 37.0 + 4.0 * (hash01(i, 1) - 0.5);
        let y = 180.0 + row as f32 * 37.0 + 4.0 * (hash01(i, 2) - 0.5);
        let a = std::f32::consts::PI + hash01(i, 3) - 0.5;
        s.enemy_bullets.push(bullet(kind, x, y, a, 160.0));
    }
    BuiltScene::new(s)
}

fn megalith(phase: u8) -> BossView {
    let part = |id, kind, x: f32, y: f32, r| PartView {
        id,
        kind,
        x,
        y,
        prev_x: x,
        prev_y: y,
        radius: r,
        hp: 100,
        max_hp: 100,
        alive: true,
        telegraph: None,
    };
    BossView {
        kind: BossKind::Megalith,
        x: 300.0,
        y: 190.0,
        prev_x: 300.0,
        prev_y: 190.0,
        phase,
        phase_count: 3,
        phase_hp: 400,
        phase_max_hp: 1000,
        invulnerable: false,
        overload: Some(200),
        telegraph: None,
        timeout_ticks_left: 3600,
        parts: vec![
            part(0, PartKind::Core, 300.0, 190.0, 40.0),
            part(1, PartKind::Emitter, 150.0, 200.0, 22.0),
            part(2, PartKind::Emitter, 450.0, 200.0, 22.0),
            part(3, PartKind::Emitter, 230.0, 290.0, 22.0),
            part(4, PartKind::Emitter, 370.0, 290.0, 22.0),
        ],
        entrance_progress: 1.0,
        defeat_progress: 0.0,
    }
}

/// Megalith P3 Overload: 220 bullets, focus fire on a hit core, Needle
/// streams down the shot column.
fn boss_overload_focus() -> BuiltScene {
    let mut s = base(2400);
    s.state = ViewState::Boss;
    s.sector = 3;
    s.boss = Some(megalith(3));
    s.player.focus = true;
    s.player.x = 300.0;
    s.player.y = 690.0;
    s.player.prev_x = 300.0;
    s.player.prev_y = 690.0;
    for i in 0..12 {
        s.player_shots.push(shot(
            Weapon::Cannon,
            296.0 + (i % 2) as f32 * 8.0,
            640.0 - i as f32 * 36.0,
            true,
        ));
    }
    for i in 0..200u32 {
        let a = i as f32 * std::f32::consts::TAU / 50.0 + (i / 50) as f32 * 0.06;
        let r = 90.0 + (i / 50) as f32 * 70.0;
        s.enemy_bullets.push(bullet(
            if i % 3 == 0 {
                BulletKind::Orb
            } else {
                BulletKind::Pellet
            },
            300.0 + a.sin() * r,
            190.0 - a.cos() * r,
            a,
            140.0,
        ));
    }
    for i in 0..20u32 {
        let x = if i % 2 == 0 { 282.0 } else { 318.0 };
        s.enemy_bullets.push(bullet(
            BulletKind::Needle,
            x,
            420.0 + (i / 2) as f32 * 26.0,
            std::f32::consts::PI,
            300.0,
        ));
    }
    let mut b = BuiltScene::new(s);
    b.events.push((
        2399,
        SceneEvent::BossDamaged {
            part: None,
            x: 300.0,
            y: 230.0,
        },
    ));
    b.events.push((
        2400,
        SceneEvent::BossDamaged {
            part: None,
            x: 300.0,
            y: 230.0,
        },
    ));
    b
}

/// Focus mode with grazes and stock arcs.
fn focus_graze() -> BuiltScene {
    let mut s = base(1200);
    s.player.focus = true;
    s.player.x = 300.0;
    s.player.y = 600.0;
    s.player.prev_x = 300.0;
    s.player.prev_y = 600.0;
    s.megablast.stocks = 2;
    s.megablast.capacity = 3;
    s.enemy_bullets
        .push(bullet(BulletKind::Pellet, 318.0, 588.0, 2.5, 160.0));
    s.enemy_bullets
        .push(bullet(BulletKind::Pellet, 300.0, 600.0, 3.1, 160.0));
    s.enemy_bullets
        .push(bullet(BulletKind::Needle, 280.0, 610.0, 3.1, 160.0));
    let mut b = BuiltScene::new(s);
    b.events
        .push((1200, SceneEvent::Graze { x: 318.0, y: 588.0 }));
    b
}

fn stress() -> BuiltScene {
    let mut s = base(900);
    for i in 0..300u32 {
        let a = i as f32 * 0.21;
        let r = 60.0 + (i % 50) as f32 * 7.0;
        let kind = [BulletKind::Pellet, BulletKind::Needle, BulletKind::Orb][(i % 3) as usize];
        s.enemy_bullets.push(bullet(
            kind,
            300.0 + a.sin() * r,
            260.0 + a.cos() * r * 0.9,
            a,
            150.0,
        ));
    }
    BuiltScene::new(s)
}

/// Swatch grid position of token `i` (centre of a 60x40 cell).
pub fn swatch_center(i: usize) -> [f32; 2] {
    [60.0 + (i % 5) as f32 * 120.0, 120.0 + (i / 5) as f32 * 80.0]
}

/// Every palette token as an opaque 60x40 swatch on the `VOID` title
/// clear, plus each sector void as a swatch (step 1 acceptance).
fn swatches() -> BuiltScene {
    let mut s = base(0);
    s.state = ViewState::Title;
    let mut b = BuiltScene::new(s);
    let all: Vec<Srgba> = palette::TOKENS
        .iter()
        .map(|t| t.1)
        .chain(palette::AMBIENTS.iter().map(|a| a.void))
        .collect();
    for (i, c) in all.into_iter().enumerate() {
        b.overlay
            .push(Instance::new(RECT, swatch_center(i), [30.0, 20.0]).fill(c));
    }
    b
}

/// One gallery instance of shape `id` at half-size `h`, rotation `rot`.
pub fn gallery_instance(id: u32, center: [f32; 2], h: f32, rot: f32) -> Vec<Instance> {
    use palette::*;
    let base = Instance::new(id, center, [h, h * 0.8])
        .rot(rot)
        .stroke(1.5, YOU_CYAN)
        .fill(YOU_DEEP.a(0.35))
        .glow(4.0, 0.4);
    let one = match id {
        CIRCLE => base.fill(CLEAR).half_xy(h, h),
        ARC => base.fill(CLEAR).half_xy(h, h).param(2.0),
        CHAMFER => base.param(h * 0.3),
        RECT => base.param(2.0),
        CHEVRON => base.half_xy(h * 0.85, h).param(h * 0.45),
        HEXAGON => base.half_xy(h, h),
        CAPSULE => base
            .half_xy(h * 0.3, h)
            .fill(YOU_CYAN.a(0.45))
            .stroke(0.0, CLEAR),
        GLINT => base.fill(GOLD.a(0.85)).stroke(1.0, GOLD_HI),
        BULLET_ORB | BULLET_RICE => {
            let half = if id == BULLET_ORB {
                [h, h]
            } else {
                [h * 0.45, h]
            };
            let body = Instance::new(id, center, half)
                .rot(rot)
                .stroke(1.5, BULLET_RING)
                .fill(BULLET_CORE)
                .param(0.45);
            let glow = body.glow(3.0, 0.25).flags(GLOW_ONLY | ADDITIVE);
            return vec![glow, body.glow(3.0, 0.25)];
        }
        RETICLE => Instance::new(id, center, [3.0, 3.0])
            .stroke(0.0, YOU_HI)
            .fill(YOU_CORE),
        GRADIENT_V => Instance::new(id, center, [h, h])
            .rot(rot)
            .stroke(0.0, GOLD)
            .fill(BULLET_RING),
        STRIPES => Instance::new(id, center, [h, h * 0.5])
            .rot(rot)
            .fill(WARN.a(0.5))
            .param(rot * 10.0),
        _ => base,
    };
    vec![one]
}

/// Every shape id x 3 sizes x 4 rotations (step 2), one row per id.
fn gallery() -> BuiltScene {
    let mut s = base(0);
    s.state = ViewState::Title;
    let mut b = BuiltScene::new(s);
    for id in 0..SHAPE_COUNT {
        for (si, h) in [6.0, 10.0, 15.0].into_iter().enumerate() {
            for r in 0..4 {
                let rot = r as f32 * std::f32::consts::FRAC_PI_4 * 1.5;
                let x = 26.0 + (si * 4 + r) as f32 * 49.0;
                let y = 28.0 + id as f32 * 52.0;
                b.overlay.extend(gallery_instance(id, [x, y], h, rot));
            }
        }
    }
    // Additive overlaps must read brighter than either disc.
    for dx in [-8.0, 8.0] {
        b.overlay.push(
            Instance::new(CIRCLE, [300.0 + dx, 790.0], [9.0, 9.0])
                .fill(palette::YOU_CYAN.a(0.5))
                .flags(ADDITIVE),
        );
    }
    b
}
