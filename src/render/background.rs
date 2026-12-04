//! Backgrounds (ART_DIRECTION §5): L0-L2 below everything.

use super::frame::Ctx;
use super::layers::InstanceSink;
use super::palette::{self, Srgba};
use super::scene::{SceneView, ViewState};

/// The surface clear: the sector void in a sector, `VOID` elsewhere.
pub fn clear_colour(scene: &SceneView) -> Srgba {
    match scene.state {
        ViewState::Title | ViewState::Shop | ViewState::Paused => palette::VOID,
        _ => palette::ambient(scene.sector).void,
    }
}

pub fn build(_ctx: &Ctx, _sink: &mut InstanceSink) {}
