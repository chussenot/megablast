//! Megablast as a library: the deterministic simulation (`game`, `levels`,
//! `events`), the wgpu renderer (`render`) and the headless playtest
//! instruments (`playtest`), so the windowed game
//! (`src/main.rs`) and the headless studio tools (`src/bin/*`, see
//! docs/TOOLING.md) all drive the exact same code.
//!
//! Layering is unchanged from the single-binary days: nothing under
//! `game/`, `levels` or `events` touches wgpu/winit/IO; every GPU/window
//! type lives under `render/`.

pub mod audio;
pub mod events;
pub mod game;
pub mod levels;
pub mod playtest;
pub mod render;
pub mod splash;

/// Fixed simulation tick rate (120 Hz), independent of the display's
/// refresh rate. Shared by the windowed loop and every headless tool so a
/// tick means the same thing everywhere.
pub const FIXED_DT: f32 = 1.0 / 120.0;

/// Simulation ticks per second -- the inverse of [`FIXED_DT`], for tools
/// converting tick counts to seconds without float drift.
pub const TICKS_PER_SECOND: u32 = 120;
