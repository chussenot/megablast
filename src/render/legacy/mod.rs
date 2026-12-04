//! The v1 draw code, kept only until the new renderer takes over the GPU
//! path (ART_DIRECTION §8 step 2).

pub mod background;
pub mod hud;
pub mod sprites;

use super::{make_line_buffer, QuadInstance};
