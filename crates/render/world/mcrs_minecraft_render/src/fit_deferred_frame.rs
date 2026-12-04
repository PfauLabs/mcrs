use bevy::prelude::*;
use bevy::render::render_resource::PipelineCache;
use bevy::render::renderer::RenderDevice;
use bevy::render::view::ViewDepthStencilTexture;

use crate::gbuffer::DeferredFrame;
use crate::pipeline::DeferredPipelines;
use crate::terrain::Terrain;
use crate::{ImprovedTransparency, LightTint};

pub(crate) fn fit_deferred_frame(
    mut commands: Commands,
    frame: Option<ResMut<DeferredFrame>>,
    views: Populated<&ViewDepthStencilTexture, With<Camera3d>>,
    improved: Option<Res<ImprovedTransparency>>,
    pipelines: Res<DeferredPipelines>,
    terrain: Option<Res<Terrain>>,
    tint: Option<Res<LightTint>>,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
) {
    let Some(depth) = views.iter().next() else {
        return;
    };
    let improved = improved.is_some_and(|improved| improved.0)
        && terrain.is_some_and(|terrain| {
            pipelines.transparency_supported(terrain.path(), tint.as_deref())
        });
    match frame {
        Some(mut frame) => frame.fit(depth, improved, &device, &cache),
        None => commands.insert_resource(DeferredFrame::new(depth, &device, &cache)),
    }
}
