//! `InstanceSink` (ART_DIRECTION §7.5, §7.10): per-layer budgets, whole-
//! effect reservations, drop and coverage counters. It never panics and
//! never writes past the GPU buffer, whatever the scene throws at it.

use super::shapes::{clipped_area, Instance};

/// Draw layers, in draw order (§7.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    Bars,
    L0,
    L1,
    L2,
    L3,
    L4,
    L5,
    L6,
    L7,
    L8,
    L9,
    L10,
    L10b,
    L11,
    L12,
}

pub const LAYER_COUNT: usize = 15;

pub const BUDGETS: [usize; LAYER_COUNT] = [
    2, 32, 320, 384, 96, 384, 384, 256, 768, 1280, 48, 768, 8, 384, 128,
];

/// The GPU instance buffer holds exactly the sum of the budgets.
pub const TOTAL_BUDGET: usize = {
    let mut i = 0;
    let mut sum = 0;
    while i < LAYER_COUNT {
        sum += BUDGETS[i];
        i += 1;
    }
    sum
};

const _: () = assert!(TOTAL_BUDGET == 5242);

pub const ALL_LAYERS: [Layer; LAYER_COUNT] = [
    Layer::Bars,
    Layer::L0,
    Layer::L1,
    Layer::L2,
    Layer::L3,
    Layer::L4,
    Layer::L5,
    Layer::L6,
    Layer::L7,
    Layer::L8,
    Layer::L9,
    Layer::L10,
    Layer::L10b,
    Layer::L11,
    Layer::L12,
];

#[derive(Debug, Clone, Default)]
pub struct InstanceSink {
    layers: [Vec<Instance>; LAYER_COUNT],
    drops: [u32; LAYER_COUNT],
    coverage: [f64; LAYER_COUNT],
}

impl InstanceSink {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds one instance; refuses (and counts a drop) when `layer` is full.
    pub fn push(&mut self, layer: Layer, inst: Instance) -> bool {
        let i = layer as usize;
        if self.layers[i].len() >= BUDGETS[i] {
            self.drops[i] += 1;
            return false;
        }
        if layer != Layer::Bars {
            self.coverage[i] += clipped_area(&inst) as f64;
        }
        self.layers[i].push(inst);
        true
    }

    pub fn extend(&mut self, layer: Layer, insts: impl IntoIterator<Item = Instance>) {
        for inst in insts {
            self.push(layer, inst);
        }
    }

    /// Whole-effect reservation: true if `n` more instances fit in `layer`.
    /// On false the caller skips the effect, which is counted as `n` drops.
    pub fn reserve(&mut self, layer: Layer, n: usize) -> bool {
        let i = layer as usize;
        if self.layers[i].len() + n > BUDGETS[i] {
            self.drops[i] += n as u32;
            return false;
        }
        true
    }

    pub fn len(&self, layer: Layer) -> usize {
        self.layers[layer as usize].len()
    }

    pub fn is_empty(&self) -> bool {
        self.layers.iter().all(Vec::is_empty)
    }

    pub fn layer(&self, layer: Layer) -> &[Instance] {
        &self.layers[layer as usize]
    }

    pub fn layer_mut(&mut self, layer: Layer) -> &mut Vec<Instance> {
        &mut self.layers[layer as usize]
    }

    pub fn drops(&self) -> u32 {
        self.drops.iter().sum()
    }

    pub fn drops_per_layer(&self) -> [u32; LAYER_COUNT] {
        self.drops
    }

    /// Covered logical px² (playfield layers only), the fill-cost gate.
    pub fn coverage(&self) -> f64 {
        self.coverage.iter().sum()
    }

    /// All instances in draw order, plus the first index of each layer.
    pub fn flatten(self) -> (Vec<Instance>, [u32; LAYER_COUNT + 1]) {
        let mut starts = [0u32; LAYER_COUNT + 1];
        let mut out = Vec::with_capacity(self.layers.iter().map(Vec::len).sum());
        for (i, l) in self.layers.into_iter().enumerate() {
            starts[i] = out.len() as u32;
            out.extend(l);
        }
        starts[LAYER_COUNT] = out.len() as u32;
        (out, starts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::shapes::{Instance, CIRCLE, RECT};

    #[test]
    fn ten_thousand_pushes_never_panic_and_count_drops() {
        let mut sink = InstanceSink::new();
        for i in 0..10_000 {
            sink.push(
                ALL_LAYERS[i % LAYER_COUNT],
                Instance::new(CIRCLE, [0.0; 2], [1.0; 2]),
            );
        }
        let kept: usize = ALL_LAYERS.iter().map(|&l| sink.len(l)).sum();
        assert!(kept <= TOTAL_BUDGET);
        assert_eq!(kept + sink.drops() as usize, 10_000);
    }

    #[test]
    fn reservations_are_all_or_nothing() {
        let mut sink = InstanceSink::new();
        assert!(sink.reserve(Layer::L10b, 8));
        assert!(!sink.reserve(Layer::L10b, 9));
        assert_eq!(sink.drops(), 9);
    }

    #[test]
    fn coverage_sums_clipped_quad_area() {
        let mut sink = InstanceSink::new();
        // A 600x800 rect (ext includes the 1.5 AA pad) covers the field.
        sink.push(
            Layer::L2,
            Instance::new(RECT, [300.0, 400.0], [300.0, 400.0]),
        );
        sink.push(Layer::L5, Instance::new(RECT, [-100.0, 0.0], [10.0, 10.0]));
        assert!((sink.coverage() - 480_000.0).abs() < 1.0);
        sink.push(
            Layer::Bars,
            Instance::new(RECT, [300.0, 400.0], [300.0, 400.0]),
        );
        assert!((sink.coverage() - 480_000.0).abs() < 1.0);
    }

    #[test]
    fn flatten_keeps_layer_order() {
        let mut sink = InstanceSink::new();
        sink.push(Layer::L10, Instance::new(CIRCLE, [1.0, 0.0], [1.0; 2]));
        sink.push(Layer::L0, Instance::new(CIRCLE, [2.0, 0.0], [1.0; 2]));
        let (all, starts) = sink.flatten();
        assert_eq!(all[0].center[0], 2.0);
        assert_eq!(starts[Layer::L10 as usize], 1);
        assert_eq!(starts[LAYER_COUNT], 2);
    }
}
