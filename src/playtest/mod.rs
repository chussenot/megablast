//! Headless playtesting instruments for the whole studio (see
//! docs/TOOLING.md). Pure logic -- no GPU, no window, no wall clock -- so
//! everything here runs in `cargo test` and on a headless box:
//!
//! * `autopilot`: a deterministic bot that plays the real game through
//!   `Input`, at three skill levels.

pub mod autopilot;

pub use autopilot::{Autopilot, Skill};
