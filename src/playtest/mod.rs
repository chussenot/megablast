//! Headless playtesting instruments for the whole studio (see
//! docs/TOOLING.md). Pure logic -- no GPU, no window, no wall clock -- so
//! everything here runs in `cargo test` and on a headless box:
//!
//! * `autopilot`: a deterministic bot that plays the real game through
//!   `Input`, at three skill levels.
//! * `metrics`: plays complete games with the bot and records balance
//!   metrics from `GameEvent`s + polled `Game` state (simbot's engine).
//! * `report`: aggregates and renders those metrics as a table or JSON.
//! * `scenario`: scripted routes to moments worth a screenshot (title,
//!   shop, boss, ...) for the `snapshot` tool.
//! * `png`: a dependency-free PNG encoder for those screenshots.

pub mod autopilot;
pub mod metrics;
pub mod png;
pub mod report;
pub mod scenario;

pub use autopilot::{Autopilot, Skill};
