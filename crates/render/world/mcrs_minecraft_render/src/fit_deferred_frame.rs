use bevy::prelude::*;
use bevy::render::render_resource::PipelineCache;
use bevy::render::renderer::RenderDevice;
use bevy::render::view::ViewDepthStencilTexture;

use crate::pipeline::DeferredPipelines;
use mcrs_minecraft_render_deferred::DeferredFrame;
use mcrs_minecraft_render_frame::{ImprovedFog, ImprovedTransparency, LightTint, RenderPath};

pub(crate) fn fit_deferred_frame(
    mut commands: Commands,
    frame: Option<ResMut<DeferredFrame>>,
    views: Populated<&ViewDepthStencilTexture, With<Camera3d>>,
    improved: Option<Res<ImprovedTransparency>>,
    improved_fog: Option<Res<ImprovedFog>>,
    pipelines: Res<DeferredPipelines>,
    path: Res<RenderPath>,
    tint: Option<Res<LightTint>>,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
) {
    let Some(depth) = views.iter().next() else {
        return;
    };
    let images = improved.is_some_and(|improved| improved.0)
        || improved_fog.is_some_and(|improved| improved.0);
    let improved = images && pipelines.transparency_supported(*path, tint.as_deref());
    match frame {
        Some(mut frame) => frame.fit(depth, improved, &device, &cache),
        None => commands.insert_resource(DeferredFrame::new(depth, &device, &cache)),
    }
}
