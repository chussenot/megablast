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

pub const NAMES: &[&str] = &["swatches", "showcase", "stress"];

pub fn build(name: &str) -> Option<BuiltScene> {
    Some(match name {
        "swatches" => swatches(),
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

fn showcase() -> BuiltScene {
    let mut s = base(600);
    for i in 0..160u32 {
        let kind = [
            BulletKind::Pellet,
            BulletKind::Needle,
            BulletKind::Orb,
            BulletKind::Heavy,
        ][(i % 4) as usize];
        let x = 40.0 + 520.0 * hash01(i, 1);
        let y = 120.0 + 420.0 * hash01(i, 2);
        s.enemy_bullets.push(bullet(
            kind,
            x,
            y,
            std::f32::consts::PI + hash01(i, 3) - 0.5,
            160.0,
        ));
    }
    BuiltScene::new(s)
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
