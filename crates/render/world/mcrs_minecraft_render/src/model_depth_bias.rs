use bevy::prelude::*;
use bevy::render::render_resource::DepthBiasState;

use mcrs_minecraft_mesh_format::{DrawKind, QuadFormat};

pub(crate) const MODEL_DEPTH_BIAS: DepthBiasState = DepthBiasState {
    constant: 2,
    slope_scale: 1.0,
    clamp: 0.0,
};

pub(crate) fn model_depth_bias(kind: DrawKind) -> DepthBiasState {
    if kind.format == QuadFormat::Model && kind.writes_depth() {
        MODEL_DEPTH_BIAS
    } else {
        default()
    }
}
