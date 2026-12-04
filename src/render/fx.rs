//! Event-stamped FX (ART_DIRECTION §4): closed-form functions of age.

use super::frame::Ctx;
use super::layers::InstanceSink;

pub fn build(_ctx: &Ctx, _sink: &mut InstanceSink) {}

/// Screen shake (§4.5), applied after every layer is built.
pub fn apply_shake(_ctx: &Ctx, _sink: &mut InstanceSink) {}
