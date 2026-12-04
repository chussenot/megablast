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
    /// How long ago, in UI time, the scene's events arrived.
    pub event_ui_age: f32,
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
            event_ui_age: 0.0,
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
            l.ui = self.ui_time - self.event_ui_age;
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
    "roster",
    "megablast_05",
    "megablast_20",
    "megablast_50",
    "fx_mix",
    "fx_mix_reduced",
    "boss_sentinel_p1",
    "boss_sentinel_p2",
    "boss_warden_p1",
    "boss_warden_p2",
    "boss_crucible_p1",
    "boss_crucible_p2",
    "boss_crucible_p3",
    "boss_megalith_p1",
    "boss_megalith_p2",
    "boss_megalith_p3",
    "boss_defeat_start",
    "boss_defeat_mid",
    "boss_defeat_end",
    "title",
    "attract",
    "sector_intro",
    "boss_warning",
    "tally",
    "shop",
    "pause",
    "game_over",
    "victory",
    "wipe_mid",
    "hud_states_1",
    "hud_states_2",
    "hud_states_3",
    "sector_1",
    "sector_2",
    "sector_3",
    "letterbox_1000x700",
    "hidpi_1200x1600",
    "min_450x600",
];

pub fn build(name: &str) -> Option<BuiltScene> {
    Some(match name {
        "swatches" => swatches(),
        "gallery" => gallery(),
        "boss_overload_focus" => boss_overload_focus(),
        "focus_graze" => focus_graze(),
        "showcase" => showcase(),
        "stress" => stress(),
        "roster" => roster(),
        "megablast_05" => megablast_at(0.05),
        "megablast_20" => megablast_at(0.20),
        "megablast_50" => megablast_at(0.50),
        "fx_mix" => fx_mix(EffectsLevel::Full),
        n if n.starts_with("boss_defeat_") => boss_defeat(&n[12..]),
        n if n.starts_with("boss_") && n.len() > 8 && n.as_bytes()[n.len() - 2] == b'p' => {
            let phase = n.as_bytes()[n.len() - 1] - b'0';
            let kind = match &n[5..n.len() - 3] {
                "sentinel" => BossKind::Sentinel,
                "warden" => BossKind::Warden,
                "crucible" => BossKind::Crucible,
                _ => BossKind::Megalith,
            };
            boss_scene(kind, phase)
        }
        "title" | "attract" | "sector_intro" | "boss_warning" | "tally" | "shop" | "pause"
        | "game_over" | "victory" | "wipe_mid" => screen(name),
        "fx_mix_reduced" => fx_mix(EffectsLevel::Reduced),
        "hud_states_1" => hud_states(1),
        "hud_states_2" => hud_states(2),
        "hud_states_3" => hud_states(3),
        "sector_1" => sector(1),
        "sector_2" => sector(2),
        "sector_3" => sector(3),
        "letterbox_1000x700" => sized(hud_states(2), [1000, 700]),
        "hidpi_1200x1600" => sized(hud_states(2), [1200, 1600]),
        "min_450x600" => sized(hud_states(2), [450, 600]),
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

/// 300 bullets, ~1,000 FX instances and a boss (§8 `stress`).
fn stress() -> BuiltScene {
    let mut s = base(900);
    s.state = ViewState::Boss;
    s.boss = Some(megalith(2));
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
    let mut b = BuiltScene::new(s);
    for i in 0..80u32 {
        let (x, y) = (40.0 + hash01(i, 9) * 520.0, 80.0 + hash01(i, 10) * 600.0);
        let kind = [
            EnemyKind::Loom,
            EnemyKind::Lancer,
            EnemyKind::Mote,
            EnemyKind::Bulwark,
        ][(i % 4) as usize];
        b.events.push((
            880 + (i % 18) as u64,
            SceneEvent::EnemyDied {
                id: i,
                kind,
                x,
                y,
                by_megablast: false,
                facing: 3.1,
            },
        ));
    }
    for i in 0..32u32 {
        b.events.push((
            898 + (i % 2) as u64,
            SceneEvent::EnemyDamaged {
                id: i,
                kind: EnemyKind::Loom,
                x: 100.0 + i as f32 * 12.0,
                y: 300.0,
            },
        ));
    }
    b.events.push((
        895,
        SceneEvent::BulletsCancelled {
            positions: (0..200)
                .map(|i| {
                    (
                        20.0 + (i % 20) as f32 * 28.0,
                        420.0 + (i / 20) as f32 * 24.0,
                        BulletKind::Pellet,
                    )
                })
                .collect(),
            pays: true,
        },
    ));
    b.events.push((
        880,
        SceneEvent::BossPartDestroyed {
            part: 1,
            x: 150.0,
            y: 200.0,
        },
    ));
    b
}

/// The Megablast at `t` s after firing (§4.2): the wave at the sim's
/// radius, bullets outside it, shards morphing inside it.
fn megablast_at(t: f32) -> BuiltScene {
    let t0 = 1000u64;
    let dt = (t * 120.0).round() as u64;
    let mut s = base(t0 + dt);
    let (cx, cy) = (300.0, 620.0);
    s.player.x = cx;
    s.player.y = cy;
    s.player.prev_x = cx;
    s.player.prev_y = cy;
    s.player.invuln = 240;
    s.player.invuln_cause = Some(InvulnCause::Megablast);
    let r = 1250.0 * dt as f32 / 120.0;
    s.megablast.shockwave = Some(Shockwave {
        x: cx,
        y: cy,
        radius: r,
        prev_radius: r,
        ticks: dt as u32,
    });
    let mut id = 0;
    for i in 0..180u32 {
        let x = 20.0 + (i % 15) as f32 * 40.0;
        let y = 90.0 + (i / 15) as f32 * 52.0;
        let d = (x - cx).hypot(y - cy);
        let kind = [BulletKind::Pellet, BulletKind::Orb, BulletKind::Needle][(i % 3) as usize];
        if d > r {
            s.enemy_bullets.push(bullet(kind, x, y, 3.1, 150.0));
        } else {
            // Converted when the wavefront passed: age since then.
            let age = ((r - d) / 1250.0 * 120.0) as u32;
            let mut k = pickup(id, PickupKind::Shard, x, y);
            k.age = age;
            k.from = Some(kind);
            k.homing = age > 36;
            if k.homing {
                let (dx, dy) = (cx - x, cy - y);
                let n = dx.hypot(dy).max(1.0);
                k.vx = dx / n * 700.0;
                k.vy = dy / n * 700.0;
            }
            s.pickups.push(k);
            id += 1;
        }
    }
    let mut b = BuiltScene::new(s);
    b.events
        .push((t0, SceneEvent::MegablastFired { x: cx, y: cy }));
    b
}

/// A mix of FX mid-flight: deaths S/M/L, sparks, grazes, cancels and a
/// player hit (step 6), at FULL or REDUCED effects.
fn fx_mix(effects: EffectsLevel) -> BuiltScene {
    let mut s = base(1200);
    s.player.focus = true;
    let mut b = BuiltScene::new(s);
    b.effects = effects;
    let died = |id, kind, x, y| SceneEvent::EnemyDied {
        id,
        kind,
        x,
        y,
        by_megablast: id == 3,
        facing: 3.1,
    };
    b.events = vec![
        (1180, died(0, EnemyKind::Mote, 120.0, 180.0)),
        (1170, died(1, EnemyKind::Bulwark, 300.0, 200.0)),
        (1185, died(2, EnemyKind::Loom, 480.0, 180.0)),
        (1175, died(3, EnemyKind::Lancer, 150.0, 400.0)),
        (
            1160,
            SceneEvent::BossPartDestroyed {
                part: 2,
                x: 420.0,
                y: 400.0,
            },
        ),
        (
            1196,
            SceneEvent::EnemyDamaged {
                id: 9,
                kind: EnemyKind::Skiff,
                x: 300.0,
                y: 520.0,
            },
        ),
        (1195, SceneEvent::Graze { x: 316.0, y: 690.0 }),
        (
            1193,
            SceneEvent::BulletsCancelled {
                positions: vec![
                    (250.0, 600.0, BulletKind::Orb),
                    (350.0, 600.0, BulletKind::Pellet),
                ],
                pays: false,
            },
        ),
        (
            1190,
            SceneEvent::PlayerHit {
                x: 300.0,
                y: 700.0,
                hull_left: 2,
            },
        ),
    ];
    b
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

/// A sector's background (§8 step 9) behind the ship and the HUD, well
/// into the sector so every layer has scrolled.
fn sector(n: u8) -> BuiltScene {
    let mut s = base(7_200);
    s.sector = n;
    s.sector_name = ["HALO DRIFT", "FOUNDRY WARD", "THE CORE"][n as usize - 1].into();
    s.scroll_speed = 60.0;
    s.bg_scroll_y = 3_456.0;
    s.scroll_y = s.bg_scroll_y;
    BuiltScene::new(s)
}

fn sized(mut b: BuiltScene, size: [u32; 2]) -> BuiltScene {
    b.size = size;
    b
}

fn sentinel() -> BossView {
    BossView {
        kind: BossKind::Sentinel,
        x: 300.0,
        y: 170.0,
        prev_x: 300.0,
        prev_y: 170.0,
        phase: 1,
        phase_count: 2,
        phase_hp: 260,
        phase_max_hp: 400,
        invulnerable: false,
        overload: None,
        telegraph: None,
        timeout_ticks_left: 400,
        parts: vec![
            boss_part(0, PartKind::Core, 300.0, 170.0, 26.0),
            boss_part(1, PartKind::Emitter, 250.0, 178.0, 16.0),
            boss_part(2, PartKind::Emitter, 350.0, 178.0, 16.0),
        ],
        entrance_progress: 1.0,
        defeat_progress: 0.0,
    }
}

fn boss_part(id: u32, kind: PartKind, x: f32, y: f32, r: f32) -> PartView {
    PartView {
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
    }
}

/// HUD states (step 4). 1: hull 3, empty meter, capacity 1, live chain,
/// the Focus hint, EXTEND. 2: hull 2 just lost, meter 50%, 1 of 2 stocks,
/// a broken chain, the Sentinel with pips, the ESCAPE countdown. 3: hull 1,
/// full meter with 3 of 3 stocks, Megalith OVERLOAD, the ship at the
/// bottom-left so the hull group fades to α 0.3.
fn hud_states(n: u8) -> BuiltScene {
    let mut s = base(1800);
    s.state = ViewState::Playing;
    let mut events = Vec::new();
    match n {
        1 => {
            s.chain = ChainView {
                count: 37,
                multiplier: 3,
                timer: 70,
                window: 120,
                best: 37,
                frozen: false,
            };
            s.hint = Some((Hint::Focus, 120));
            s.score = 48_250;
            events.push((1750, SceneEvent::Extend));
            s.lives = 4;
        }
        2 => {
            s.state = ViewState::Boss;
            s.sector = 2;
            s.sector_name = "FOUNDRY WARD".into();
            s.player.hull = 2;
            s.megablast.meter = 500.0;
            s.megablast.stocks = 1;
            s.megablast.capacity = 2;
            s.boss = Some(sentinel());
            events.push((1790, SceneEvent::ChainBroken { count: 52 }));
            events.push((
                1785,
                SceneEvent::PlayerHit {
                    x: 300.0,
                    y: 700.0,
                    hull_left: 2,
                },
            ));
            events.push((1797, SceneEvent::CreditCollected { value: 5 }));
        }
        _ => {
            s.state = ViewState::Boss;
            s.sector = 3;
            s.sector_name = "THE CORE".into();
            s.player.hull = 1;
            s.player.x = 40.0;
            s.player.y = 770.0;
            s.player.prev_x = 40.0;
            s.player.prev_y = 770.0;
            s.megablast.meter = 1000.0;
            s.megablast.stocks = 3;
            s.megablast.capacity = 3;
            s.megablast.full = true;
            s.boss = Some(megalith(3));
            s.lives = 1;
        }
    }
    let mut b = BuiltScene::new(s);
    b.events = events;
    b
}

pub const ROSTER: [EnemyKind; 7] = [
    EnemyKind::Mote,
    EnemyKind::Skiff,
    EnemyKind::Lancer,
    EnemyKind::Riser,
    EnemyKind::Loom,
    EnemyKind::Bastion,
    EnemyKind::Bulwark,
];

/// Column x of the roster: normal, hit, telegraphing, damaged.
pub const ROSTER_COLS: [f32; 4] = [80.0, 210.0, 340.0, 470.0];

pub fn roster_pos(row: usize, col: usize) -> [f32; 2] {
    [ROSTER_COLS[col], 100.0 + row as f32 * 84.0]
}

/// The telegraph each kind shows in the roster (GD `Telegraph`).
pub fn roster_telegraph(kind: EnemyKind) -> TelegraphShape {
    match kind {
        EnemyKind::Skiff => TelegraphShape::Flash,
        EnemyKind::Lancer => TelegraphShape::AimLine {
            angle: std::f32::consts::PI + 0.3,
        },
        EnemyKind::Loom => TelegraphShape::Fan {
            angle: std::f32::consts::PI,
            step: 0.3,
            count: 5,
        },
        EnemyKind::Bulwark => TelegraphShape::Ring {
            count: 12,
            angle0: 0.0,
        },
        _ => TelegraphShape::Glow,
    }
}

/// Step 5: every kind normal, under hit feedback, telegraphing and below
/// 25% HP; every `telegraph_prims` kind, edge warnings on all four edges
/// and the collection line along the bottom.
fn roster() -> BuiltScene {
    // A tick where the Mote's seeded wobble is ~0, so its box is upright.
    let phase = super::frame::hash01(0, 7) * std::f32::consts::TAU;
    let ticks = (1200..1320u64)
        .min_by(|&a, &b| {
            let w = |t: u64| {
                ((t as f32 / 120.0) * std::f32::consts::TAU + phase)
                    .sin()
                    .abs()
            };
            w(a).total_cmp(&w(b))
        })
        .unwrap();
    let mut s = base(ticks);
    s.state = ViewState::Playing;
    s.player.x = 560.0;
    s.player.y = 700.0;
    s.player.prev_x = 560.0;
    s.player.prev_y = 700.0;
    let mut events = Vec::new();
    for (row, kind) in ROSTER.into_iter().enumerate() {
        for col in 0..4 {
            let [x, y] = roster_pos(row, col);
            let id = (row * 4 + col) as u32;
            let mut e = enemy(id, kind, x, y);
            match col {
                1 => events.push((ticks, SceneEvent::EnemyDamaged { id, kind, x, y })),
                2 => {
                    e.telegraph = Some(Telegraph {
                        ticks: 30,
                        duration: 60,
                        shape: roster_telegraph(kind),
                    })
                }
                3 => e.hp = 2,
                _ => {}
            }
            s.enemies.push(e);
        }
    }
    let prim = |kind, a, b| TelegraphPrim {
        kind,
        a,
        b,
        progress: 0.5,
    };
    s.telegraph_prims = vec![
        prim(PrimKind::Line, [540.0, 120.0], [540.0, 220.0]),
        prim(PrimKind::Tick, [560.0, 260.0], [560.0, 272.0]),
        prim(PrimKind::Bracket, [540.0, 320.0], [540.0, 340.0]),
        prim(PrimKind::Arc, [550.0, 420.0], [580.0, 420.0]),
    ];
    let warn = |edge, offset, kind| EdgeWarning {
        edge,
        offset,
        ticks_left: 70,
        duration: 144,
        kind,
    };
    s.edge_warnings = vec![
        warn(Edge::Top, 540.0, EnemyKind::Skiff),
        warn(Edge::Left, 690.0, EnemyKind::Mote),
        warn(Edge::Right, 520.0, EnemyKind::Lancer),
        warn(Edge::Bottom, 150.0, EnemyKind::Riser),
    ];
    s.collect_line_y = Some(740.0);
    let mut b = BuiltScene::new(s);
    b.events = events;
    b
}

fn menu(kind: MenuKind, items: &[&str], cursor: usize) -> Option<MenuView> {
    Some(MenuView {
        kind,
        items: items.iter().map(|s| s.to_string()).collect(),
        cursor,
        confirm_prompt: false,
    })
}

fn tally_view(victory: bool) -> Option<TallyView> {
    let mut lines = vec![
        ("ENEMIES DOWN".to_string(), 312, 3_120),
        ("BEST CHAIN".to_string(), 88, 4_400),
        ("GRAZES".to_string(), 140, 1_400),
        ("NO-MISS BONUS".to_string(), 1, 10_000),
    ];
    if victory {
        lines.push(("LIVES LEFT".into(), 2, 20_000));
        lines.push(("CREDITS LEFT".into(), 640, 6_400));
    }
    Some(TallyView {
        revealed: lines.len(),
        lines,
        rank: Some(if victory { 'S' } else { 'A' }),
        total: 2_450_000,
    })
}

fn shop_view() -> Option<ShopView> {
    let item = |name: &str, desc: &str, level, max_level, price: Option<u32>, affordable, owned| {
        ItemView {
            name: name.into(),
            desc: desc.into(),
            level,
            max_level,
            price,
            affordable,
            owned,
            sell_value: price.unwrap_or(0) / 2,
        }
    };
    Some(ShopView {
        items: vec![
            item(
                "CANNON T3",
                "WIDER, HEAVIER MAIN GUN",
                2,
                4,
                Some(900),
                true,
                true,
            ),
            item(
                "WING GUNS",
                "FOCUS-ONLY SIDE GUNS",
                1,
                2,
                Some(450),
                true,
                true,
            ),
            item("TAIL GUN", "COVERS THE REAR", 0, 1, Some(300), true, false),
            item(
                "DRONE",
                "ABSORBS BULLETS, FIRES WITH YOU",
                1,
                2,
                Some(1_600),
                false,
                true,
            ),
            item(
                "MAGNET",
                "PULLS CREDITS FROM FURTHER AWAY",
                0,
                2,
                Some(250),
                true,
                false,
            ),
            item(
                "CAPACITOR",
                "ONE MORE MEGABLAST STOCK",
                1,
                2,
                Some(1_200),
                true,
                true,
            ),
            item(
                "REPAIR",
                "RESTORES ONE HULL SEGMENT",
                0,
                0,
                Some(120),
                true,
                false,
            ),
            item("EXTRA SHIP", "ONE MORE LIFE", 2, 2, None, false, true),
        ],
        cursor: 1,
        sell_hold: 0.4,
    })
}

/// One hand-built frame per screen (§6.5) plus `wipe_mid` (§6.6).
fn screen(name: &str) -> BuiltScene {
    let mut s = base(3000);
    s.state_ticks = 300;
    let mut events = Vec::new();
    let mut ui_age = 0.0;
    match name {
        "title" => {
            s.state = ViewState::Title;
            s.menu = menu(MenuKind::Title, &["START", "EFFECTS: FULL", "QUIT"], 0);
        }
        "attract" => {
            s.state = ViewState::Attract;
            s.attract = true;
        }
        "sector_intro" => {
            s.state = ViewState::SectorIntro;
            s.sector = 2;
            s.sector_name = "FOUNDRY WARD".into();
            s.state_ticks = 120;
        }
        "boss_warning" => {
            s.state = ViewState::BossWarning;
            s.boss = Some(megalith(1));
            s.state_ticks = 160;
        }
        "tally" | "victory" => {
            s.state = if name == "tally" {
                ViewState::SectorClear
            } else {
                ViewState::Victory
            };
            s.tally = tally_view(name == "victory");
            events.push((3000, SceneEvent::TallyDone));
            ui_age = 2.0;
        }
        "shop" => {
            s.state = ViewState::Shop;
            s.sector = 2;
            s.shop = shop_view();
        }
        "pause" => {
            s.state = ViewState::Paused;
            s.menu = menu(
                MenuKind::Pause,
                &["RESUME", "RESTART RUN", "QUIT TO TITLE"],
                0,
            );
            s.enemy_bullets
                .push(bullet(BulletKind::Orb, 200.0, 300.0, 3.1, 100.0));
        }
        "game_over" => {
            s.state = ViewState::GameOver;
            s.score = 9_100_000;
            s.chain.best = 88;
            s.sector = 2;
            s.menu = menu(MenuKind::GameOver, &["RETRY", "TITLE"], 0);
        }
        _ => {
            // wipe_mid: 0.2 s into the covering sweep from Title to Intro.
            s.state = ViewState::Title;
            s.menu = menu(MenuKind::Title, &["START", "EFFECTS: FULL", "QUIT"], 0);
            events.push((
                3000,
                SceneEvent::StateChanged {
                    to: ViewState::SectorIntro,
                },
            ));
            ui_age = 0.2;
        }
    }
    let mut b = BuiltScene::new(s);
    b.events = events;
    b.event_ui_age = ui_age;
    b
}

/// A boss in `phase` (step 8): phase 2 shows the post-break shield and
/// a destroyed part; later phases keep the part destroyed.
fn boss_view(kind: BossKind, phase: u8) -> BossView {
    let mut b = match kind {
        BossKind::Megalith => megalith(phase),
        _ => sentinel(),
    };
    b.kind = kind;
    b.phase = phase;
    b.overload = None;
    let (cr, parts): (f32, Vec<(f32, f32, f32)>) = match kind {
        BossKind::Sentinel | BossKind::SentinelMk2 => {
            (26.0, vec![(-50.0, 8.0, 16.0), (50.0, 8.0, 16.0)])
        }
        BossKind::Warden => (30.0, vec![(-80.0, 12.0, 20.0), (80.0, 12.0, 20.0)]),
        BossKind::Crucible => (34.0, vec![(-110.0, 40.0, 24.0), (110.0, 40.0, 24.0)]),
        BossKind::Megalith => (
            40.0,
            vec![
                (-150.0, 10.0, 22.0),
                (150.0, 10.0, 22.0),
                (-70.0, 100.0, 22.0),
                (70.0, 100.0, 22.0),
            ],
        ),
    };
    b.phase_count = match kind {
        BossKind::Sentinel | BossKind::SentinelMk2 | BossKind::Warden => 2,
        _ => 3,
    };
    let (x, y) = (300.0, 200.0);
    b.x = x;
    b.y = y;
    b.prev_x = x;
    b.prev_y = y;
    b.parts =
        std::iter::once(boss_part(0, PartKind::Core, x, y, cr))
            .chain(parts.iter().enumerate().map(|(i, &(dx, dy, r))| {
                boss_part(i as u32 + 1, PartKind::Emitter, x + dx, y + dy, r)
            }))
            .collect();
    if phase >= 2 {
        b.parts[1].alive = false;
    }
    b.invulnerable = phase == 2;
    if kind == BossKind::Megalith && phase == 3 {
        b.overload = Some(200);
    }
    b
}

fn boss_scene(kind: BossKind, phase: u8) -> BuiltScene {
    let mut s = base(2400);
    s.state = ViewState::Boss;
    s.sector = match kind {
        BossKind::Warden => 1,
        BossKind::Sentinel | BossKind::Crucible => 2,
        _ => 3,
    };
    s.boss = Some(boss_view(kind, phase));
    if phase == 1 {
        s.boss.as_mut().unwrap().parts[2].telegraph = Some(Telegraph {
            ticks: 40,
            duration: 60,
            shape: TelegraphShape::Glow,
        });
    }
    let mut b = BuiltScene::new(s);
    if phase == 2 {
        b.events
            .push((2335, SceneEvent::BossPhaseChanged { phase: 2 }));
    }
    b
}

/// The Crucible's defeat chain at its start, middle and end (step 8).
fn boss_defeat(at: &str) -> BuiltScene {
    let t = match at {
        "start" => 2010u64,
        "mid" => 2240,
        _ => 2490,
    };
    let mut s = base(t);
    s.state = ViewState::BossDefeated;
    let mut boss = boss_view(BossKind::Crucible, 3);
    boss.defeat_progress = ((t - 2000) as f32 / 480.0).min(1.0);
    s.boss = Some(boss);
    let mut b = BuiltScene::new(s);
    for k in 0..10u64 {
        let tick = 2000 + k * 48;
        if tick <= t {
            let a = k as f32 * 2.1;
            b.events.push((
                tick,
                SceneEvent::BossExplosion {
                    x: 300.0 + 80.0 * a.sin(),
                    y: 200.0 + 50.0 * a.cos(),
                    large: k % 3 == 2,
                },
            ));
        }
    }
    if t >= 2480 {
        b.events
            .push((2480, SceneEvent::BossDefeated { x: 300.0, y: 200.0 }));
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::hud::{FIELD_BOTTOM, FIELD_TOP};
    use crate::render::layers::Layer;
    use crate::render::shapes::quad_bounds;
    use crate::render::text::{fallback_chars, font_system, TextLayer};

    /// §6.1: every UI string any scene emits shapes entirely in its own
    /// face, with no fallback and no `.notdef`.
    #[test]
    fn every_ui_string_has_glyphs_in_its_face() {
        let mut fs = font_system();
        for name in NAMES {
            for t in build(name).unwrap().frame().texts {
                let bad = fallback_chars(&mut fs, &t.text, t.style);
                assert!(
                    bad.is_empty(),
                    "{name}: {:?} in {:?} falls back for {bad:?}",
                    t.text,
                    t.style
                );
            }
        }
    }

    /// §8 step 4: no L11 quad or HUD text inside the field (y 76-744)
    /// during play, so nothing in the HUD can sit over a bullet.
    #[test]
    fn hud_stays_out_of_the_field() {
        for name in ["hud_states_1", "hud_states_2", "hud_states_3", "showcase"] {
            let data = build(name).unwrap().frame();
            for inst in &data.instances[data.range(Layer::L11, Layer::L11).start as usize
                ..data.range(Layer::L11, Layer::L11).end as usize]
            {
                let (off, ext) = quad_bounds(inst.shape, inst.half, inst.p);
                let r = (ext[0] * inst.rot.sin()).abs() + (ext[1] * inst.rot.cos()).abs();
                let (y0, y1) = (inst.center[1] + off[1] - r, inst.center[1] + off[1] + r);
                assert!(
                    y1 <= FIELD_TOP + 2.0 || y0 >= FIELD_BOTTOM - 2.0,
                    "{name}: {inst:?}"
                );
            }
            for t in data.texts.iter().filter(|t| t.layer == TextLayer::Hud) {
                let bottom = t.y + t.style.spec().line * t.scale;
                assert!(bottom <= FIELD_TOP || t.y >= FIELD_BOTTOM, "{name}: {t:?}");
            }
        }
    }

    #[test]
    fn ship_at_the_bottom_left_fades_the_hull_group() {
        let data = build("hud_states_3").unwrap().frame();
        let hull = data.texts.iter().find(|t| t.text == "HULL").unwrap();
        assert!((hull.color.alpha() - 0.3).abs() < 0.01, "{:?}", hull.color);
        let mega = data.texts.iter().find(|t| t.text == "MEGABLAST").unwrap();
        assert!(mega.color.alpha() > 0.99);
    }

    #[test]
    fn stress_carries_about_a_thousand_fx_and_a_boss() {
        let d = build("stress").unwrap().frame();
        let r = d.range(Layer::L8, Layer::L8);
        let fx = (r.end - r.start) as usize;
        assert!((900..=1280).contains(&fx), "{fx} FX instances");
        assert!(d.range(Layer::L5, Layer::L5).len() > 5, "boss parts");
        assert!(d.coverage <= 1.6e6, "coverage {}", d.coverage);
    }

    #[test]
    fn megablast_frames_stay_inside_the_megablast_fill_gate() {
        for name in ["megablast_05", "megablast_20", "megablast_50"] {
            let d = build(name).unwrap().frame();
            assert!(d.coverage <= 2.2e6, "{name}: {}", d.coverage);
            assert_eq!(d.drops, 0, "{name}");
        }
    }

    #[test]
    fn wipe_mid_shows_the_beam_and_screens_have_their_titles() {
        let d = build("wipe_mid").unwrap().frame();
        let r = d.range(Layer::L12, Layer::L12);
        let beam = d.instances[r.start as usize..r.end as usize]
            .iter()
            .find(|i| i.id() == CAPSULE)
            .expect("beam");
        assert!(
            (beam.center[1] - 640.0).abs() < 1.0,
            "beam at 0.2 s: {:?}",
            beam.center
        );
        for (name, title) in [
            ("pause", "PAUSED"),
            ("game_over", "GAME OVER"),
            ("tally", "SECTOR CLEAR"),
            ("victory", "VICTORY"),
            ("shop", "SHOP"),
            ("boss_warning", "WARNING"),
            ("sector_intro", "SECTOR 2"),
            ("attract", "PRESS ANY KEY"),
        ] {
            let texts = build(name).unwrap().frame().texts;
            assert!(texts.iter().any(|t| t.text == title), "{name}: no {title}");
        }
    }

    /// Step 8: hull, part and core roles per phase; destroyed parts in
    /// `DEAD`; the shield while invulnerable.
    #[test]
    fn boss_phases_draw_their_roles() {
        use crate::render::palette::{DEAD, HOT_CORE, T4_CRIMSON};
        for name in NAMES
            .iter()
            .filter(|n| n.starts_with("boss_") && n.contains("_p"))
        {
            let b = build(name).unwrap();
            let d = b.frame();
            let r = d.range(Layer::L5, Layer::L5);
            let l5 = &d.instances[r.start as usize..r.end as usize];
            let rgb = |c: crate::render::palette::Srgba| [c.0[0], c.0[1], c.0[2]];
            assert!(
                l5.iter().any(|i| rgb(i.c1) == rgb(T4_CRIMSON)),
                "{name}: hull"
            );
            assert!(
                l5.iter().any(|i| rgb(i.c1) == rgb(HOT_CORE)),
                "{name}: core"
            );
            let boss = b.scene.boss.as_ref().unwrap();
            if boss.parts.iter().any(|p| !p.alive) {
                assert!(
                    l5.iter().any(|i| rgb(i.c1) == rgb(DEAD)),
                    "{name}: destroyed part"
                );
            }
            if boss.invulnerable {
                assert!(
                    l5.iter()
                        .any(|i| i.id() == HEXAGON && i.c1.0[0] == 255 && i.c1.0[1] == 255),
                    "{name}: shield"
                );
            }
        }
        for at in ["start", "mid", "end"] {
            let d = build(&format!("boss_defeat_{at}")).unwrap().frame();
            assert!(d.range(Layer::L8, Layer::L8).len() >= 5, "defeat {at}");
        }
    }

    fn l6(b: &BuiltScene) -> Vec<Instance> {
        let d = b.frame();
        let r = d.range(Layer::L6, Layer::L6);
        d.instances[r.start as usize..r.end as usize].to_vec()
    }

    /// Step 5: every GD `Telegraph` kind and every prim kind adds visible
    /// L6 geometry, and no telegraph is a filled round dot or carries a
    /// bullet composite.
    #[test]
    fn every_telegraph_is_visible_and_never_a_filled_dot() {
        let roster = build("roster").unwrap();
        for inst in l6(&roster) {
            let id = inst.id();
            assert!(id != BULLET_ORB && id != BULLET_RICE, "{inst:?}");
            assert!(
                !(id == CIRCLE && inst.c2.alpha() > 0.0),
                "filled telegraph dot {inst:?}"
            );
        }
        let shapes = [
            TelegraphShape::Flash,
            TelegraphShape::Glow,
            TelegraphShape::AimLine { angle: 3.0 },
            TelegraphShape::Fan {
                angle: 3.1,
                step: 0.3,
                count: 5,
            },
            TelegraphShape::Ring {
                count: 12,
                angle0: 0.0,
            },
        ];
        for kind in ROSTER {
            for shape in shapes {
                let mut b = BuiltScene::new(base(600));
                b.scene.enemies.push(enemy(0, kind, 300.0, 300.0));
                let quiet = l6(&b).len();
                b.scene.enemies[0].telegraph = Some(Telegraph {
                    ticks: 30,
                    duration: 60,
                    shape,
                });
                assert!(l6(&b).len() > quiet, "{kind:?} {shape:?} adds nothing");
            }
        }
        for kind in [
            PrimKind::Line,
            PrimKind::Tick,
            PrimKind::Bracket,
            PrimKind::Arc,
        ] {
            let mut b = BuiltScene::new(base(600));
            b.scene.telegraph_prims.push(TelegraphPrim {
                kind,
                a: [200.0, 300.0],
                b: [260.0, 300.0],
                progress: 0.5,
            });
            assert!(!l6(&b).is_empty(), "{kind:?}");
        }
    }
}
