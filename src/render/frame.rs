//! `build_frame`: the pure CPU frame builder (ART_DIRECTION §7.1). It
//! takes no GPU types; the same input always yields byte-identical
//! instance data, which CI asserts without a GPU.

use super::layers::{InstanceSink, Layer, LAYER_COUNT};
use super::palette::{self, Srgba};
use super::scene::{EffectsLevel, SceneEvent, SceneView, ViewState};
use super::shapes::{Instance, RECT};
use super::text::TextItem;
use super::viewport::Letterbox;
use super::{background, entities, fx, hud, screens};

/// Seconds per sim tick.
pub const DT: f32 = 1.0 / 120.0;

/// What the renderer keeps of the previous tick (§7.12): entities carry
/// their own `prev_x/prev_y`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PrevFrame {
    pub scroll_y: f32,
    pub bg_scroll_y: f32,
    pub world_ticks: u64,
}

impl PrevFrame {
    pub fn of(scene: &SceneView) -> Self {
        Self {
            scroll_y: scene.scroll_y,
            bg_scroll_y: scene.bg_scroll_y,
            world_ticks: scene.world_ticks,
        }
    }
}

/// One frame's inputs (§7.13). No hidden globals.
#[derive(Debug, Clone, Copy)]
pub struct FrameInput<'a> {
    pub scene: &'a SceneView,
    pub prev: PrevFrame,
    pub alpha: f32,
    pub ui_dt: f32,
    /// Events from the ticks run since the last frame, stamped with
    /// `world_ticks`.
    pub events: &'a [(u64, SceneEvent)],
    pub effects: EffectsLevel,
}

/// One logged event: its world tick and the UI time it arrived.
#[derive(Debug, Clone, PartialEq)]
pub struct Logged {
    pub tick: u64,
    pub ui: f32,
    pub event: SceneEvent,
}

/// The renderer-held records (§7.9): the UI clock and the event log that
/// closed-form effects read. Nothing here is integrated per frame except
/// the clamped UI clock itself.
#[derive(Debug, Clone, Default)]
pub struct FrameState {
    pub ui_time: f32,
    pub log: Vec<Logged>,
}

/// Events older than this (in both clocks) cannot affect a frame.
const LOG_HORIZON_S: f32 = 4.0;
const LOG_CAP: usize = 4096;

impl FrameState {
    /// Advances the UI clock by the clamped `ui_dt` and logs the events.
    pub fn advance(&mut self, input: &FrameInput) {
        self.ui_time += input.ui_dt.clamp(0.0, 0.1);
        let now_ticks = input.scene.world_ticks;
        let ui = self.ui_time;
        self.log.retain(|l| {
            let world_age = now_ticks.saturating_sub(l.tick) as f32 * DT;
            world_age < LOG_HORIZON_S || ui - l.ui < LOG_HORIZON_S
        });
        for (tick, event) in input.events {
            let reset = matches!(
                event,
                SceneEvent::RunStarted
                    | SceneEvent::StateChanged {
                        to: ViewState::Title
                    }
            );
            if reset {
                self.log.clear();
            }
            self.log.push(Logged {
                tick: *tick,
                ui,
                event: event.clone(),
            });
        }
        if self.log.len() > LOG_CAP {
            let extra = self.log.len() - LOG_CAP;
            self.log.drain(..extra);
        }
    }
}

/// Everything the GPU submitter needs.
#[derive(Debug, Clone)]
pub struct FrameData {
    pub instances: Vec<Instance>,
    /// First instance of each layer, plus the total at the end.
    pub starts: [u32; LAYER_COUNT + 1],
    pub texts: Vec<TextItem>,
    pub clear: Srgba,
    pub viewport: Letterbox,
    pub coverage: f64,
    pub drops: u32,
}

impl FrameData {
    pub fn range(&self, from: Layer, to: Layer) -> std::ops::Range<u32> {
        self.starts[from as usize]..self.starts[to as usize + 1]
    }

    /// The instance bytes, for determinism checks.
    pub fn bytes(&self) -> &[u8] {
        bytemuck::cast_slice(&self.instances)
    }
}

/// Shared read-only context for the per-area builders.
pub struct Ctx<'a> {
    pub scene: &'a SceneView,
    pub prev: PrevFrame,
    pub alpha: f32,
    /// World time in seconds: interpolated `world_ticks · DT` (§7.8).
    pub world_time: f32,
    pub ui_time: f32,
    pub log: &'a [Logged],
    pub effects: EffectsLevel,
    /// Density ramp k (C8) from the live enemy bullet count.
    pub density: f32,
}

impl Ctx<'_> {
    /// Interpolated position from a `prev`/current pair.
    pub fn lerp_pos(&self, prev: [f32; 2], cur: [f32; 2]) -> [f32; 2] {
        let a = self.alpha;
        [
            prev[0] + (cur[0] - prev[0]) * a,
            prev[1] + (cur[1] - prev[1]) * a,
        ]
    }

    /// Bullets and shots extrapolate back from velocity (§7.12).
    pub fn back_extrapolate(&self, pos: [f32; 2], v: [f32; 2]) -> [f32; 2] {
        let k = (1.0 - self.alpha) * DT;
        [pos[0] - v[0] * k, pos[1] - v[1] * k]
    }

    /// World-time age of an event stamped at `tick`, never negative.
    pub fn age(&self, tick: u64) -> f32 {
        (self.world_time - tick as f32 * DT).max(0.0)
    }

    /// Logged events with their world age, newest last.
    pub fn events(&self) -> impl Iterator<Item = (f32, &SceneEvent)> + '_ {
        self.log.iter().map(|l| (self.age(l.tick), &l.event))
    }

    pub fn reduced(&self) -> bool {
        self.effects == EffectsLevel::Reduced
    }
}

/// Deterministic hash to [0, 1) (SplitMix64 finaliser); the render RNG.
pub fn hash01(a: u64, salt: u64) -> f32 {
    let mut x = a
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(salt.wrapping_mul(0xD1B5_4A32_D192_ED03));
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x >> 40) as f32 / (1u64 << 24) as f32
}

/// Smooth seeded value noise in [0, 1] at `rate` Hz.
pub fn value_noise(t: f32, rate: f32, seed: u64) -> f32 {
    let x = t.max(0.0) * rate;
    let i = x.floor();
    let f = x - i;
    let f = f * f * (3.0 - 2.0 * f);
    let a = hash01(i as u64, seed);
    let b = hash01(i as u64 + 1, seed);
    a + (b - a) * f
}

/// C8: k = clamp((n − 60) / 140, 0, 1).
pub fn density_k(bullets: usize) -> f32 {
    ((bullets as f32 - 60.0) / 140.0).clamp(0.0, 1.0)
}

/// Builds one frame. Pure: a function of its arguments only.
pub fn build_frame(input: &FrameInput, state: &FrameState, size: [u32; 2]) -> FrameData {
    let scene = input.scene;
    let alpha = input.alpha.clamp(0.0, 1.0);
    let ticks = input.prev.world_ticks as f64
        + (scene.world_ticks as f64 - input.prev.world_ticks as f64) * alpha as f64;
    let ctx = Ctx {
        scene,
        prev: input.prev,
        alpha,
        world_time: (ticks * DT as f64) as f32,
        ui_time: state.ui_time,
        log: &state.log,
        effects: input.effects,
        density: density_k(scene.enemy_bullets.len()),
    };
    let viewport = Letterbox::new(size[0], size[1]);
    let mut sink = InstanceSink::new();
    let mut texts = Vec::new();

    for [x0, y0, x1, y1] in viewport.bars() {
        let (w, h) = ((x1 - x0) * 0.5, (y1 - y0) * 0.5);
        if w > 0.0 && h > 0.0 {
            sink.push(
                Layer::Bars,
                Instance::new(RECT, [x0 + w, y0 + h], [w, h]).fill(palette::LETTERBOX),
            );
        }
    }

    background::build(&ctx, &mut sink);
    let bg_l2 = sink.len(Layer::L2);
    entities::build(&ctx, &mut sink);
    fx::build(&ctx, &mut sink);
    hud::build(&ctx, &mut sink, &mut texts);
    screens::build(&ctx, &mut sink, &mut texts);

    fx::apply_shake(&ctx, &mut sink, bg_l2);

    let clear = background::clear_colour(scene);
    let coverage = sink.coverage();
    let drops = sink.drops();
    let (instances, starts) = sink.flatten();
    FrameData {
        instances,
        starts,
        texts,
        clear,
        viewport,
        coverage,
        drops,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::scenes;

    #[test]
    fn build_frame_is_byte_identical_across_runs() {
        for name in scenes::NAMES {
            let b = scenes::build(name).unwrap();
            let one = b.frame();
            let two = b.frame();
            assert!(!one.instances.is_empty(), "{name}");
            assert_eq!(one.bytes(), two.bytes(), "{name}");
            assert_eq!(one.texts, two.texts, "{name}");
            assert_eq!(one.coverage, two.coverage, "{name}");
        }
    }

    #[test]
    fn stress_stays_inside_the_fill_gate() {
        let b = scenes::build("stress").unwrap();
        let data = b.frame();
        assert!(data.coverage <= 1.6e6, "coverage {}", data.coverage);
        assert_eq!(data.drops, 0);
    }

    #[test]
    fn density_ramp_is_continuous() {
        assert_eq!(density_k(0), 0.0);
        assert_eq!(density_k(60), 0.0);
        assert!((density_k(130) - 0.5).abs() < 1e-6);
        assert_eq!(density_k(500), 1.0);
        assert!(density_k(101) - density_k(100) < 0.01);
    }

    #[test]
    fn event_ages_are_never_negative_and_logs_reset_on_run_start() {
        let scene = SceneView {
            world_ticks: 100,
            ..Default::default()
        };
        let ev = [(100u64, SceneEvent::Extend), (101, SceneEvent::RunStarted)];
        let input = FrameInput {
            scene: &scene,
            prev: PrevFrame::of(&scene),
            alpha: 1.0,
            ui_dt: 1.0,
            events: &ev,
            effects: EffectsLevel::Full,
        };
        let mut st = FrameState::default();
        st.advance(&input);
        assert_eq!(st.log.len(), 1);
        assert!((st.ui_time - 0.1).abs() < 1e-6, "ui dt is clamped");
        let data = build_frame(&input, &st, [600, 800]);
        assert_eq!(data.viewport.w, 600);
    }
}
