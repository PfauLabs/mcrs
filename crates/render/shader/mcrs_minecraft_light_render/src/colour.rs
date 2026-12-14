use bevy::platform::collections::HashSet;
use bevy::prelude::*;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::view::ExtractedView;
use bevy::shader::ShaderCacheError;
use mcrs_minecraft_light_color::layout::{REGION_CELLS, WAVES};
use mcrs_minecraft_render_frame::{CameraOrigin, PassSlot, PassTimestamps};

use crate::volume::{BRICK_SIDE, Volume, colour_layout};

const WORKGROUP: u64 = 64;

#[derive(Resource)]
pub(crate) struct ColourPipelines {
    stages: [CachedComputePipelineId; 3],
}

pub(crate) fn colour_pipelines_unsettled(
    pipelines: Res<ColourPipelines>,
    cache: Res<PipelineCache>,
) -> bool {
    pipelines.stages.into_iter().any(|id| {
        !matches!(
            cache.get_compute_pipeline_state(id),
            CachedPipelineState::Ok(_)
        )
    })
}

pub(crate) fn init_colour_pipelines(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    cache: Res<PipelineCache>,
) {
    let shader = asset_server.load("embedded://mcrs_minecraft_light_render/shaders/colour.wgsl");
    let stages = ["gather", "waves", "resolve"].map(|entry| {
        cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some(format!("light colour {entry}").into()),
            layout: vec![colour_layout()],
            shader: shader.clone(),
            entry_point: Some(entry.into()),
            ..default()
        })
    });
    commands.insert_resource(ColourPipelines { stages });
}

pub(crate) fn prepare_colour_pipelines(
    pipelines: Res<ColourPipelines>,
    cache: Res<PipelineCache>,
    mut failed: Local<HashSet<CachedComputePipelineId>>,
) {
    for id in pipelines.stages {
        if let CachedPipelineState::Err(error) = cache.get_compute_pipeline_state(id)
            && !matches!(
                error,
                ShaderCacheError::ShaderNotLoaded(_)
                    | ShaderCacheError::ShaderImportNotYetAvailable
            )
            && failed.insert(id)
        {
            let label = cache.get_compute_pipeline_descriptor(id).label.as_deref();
            error!(?label, "a light colour pipeline cannot be built: {error}");
        }
    }
}

pub(crate) fn propagate_colour(
    _view: ViewQuery<&'static ExtractedView>,
    volume: Option<ResMut<Volume>>,
    pipelines: Res<ColourPipelines>,
    cache: Res<PipelineCache>,
    origin: Res<CameraOrigin>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    timestamps: Res<PassTimestamps>,
    mut ctx: RenderContext,
) {
    let Some(mut volume) = volume else {
        return;
    };
    let [Some(gather), Some(waves), Some(resolve)] =
        pipelines.stages.map(|id| cache.get_compute_pipeline(id))
    else {
        return;
    };
    let volume = &mut *volume;
    let jobs = volume.take_jobs(origin.section);
    if !jobs.records.is_empty() {
        volume.stage_jobs(&jobs, &device, &queue);
        let [even, odd] = volume.colour_groups(&device, &cache);
        let group = |wave: usize| if wave.is_multiple_of(2) { even } else { odd };
        let count = jobs.records.len() as u32;
        let workgroups =
            |cells: u64| (cells / WORKGROUP + u64::from(!cells.is_multiple_of(WORKGROUP))) as u32;
        let diagnostics = ctx.diagnostic_recorder();
        let diagnostics = diagnostics.as_deref();
        let mut pass = ctx
            .command_encoder()
            .begin_compute_pass(&ComputePassDescriptor {
                label: Some("light colour"),
                timestamp_writes: timestamps.compute(PassSlot::LightColour),
            });
        let span = diagnostics.pass_span(&mut pass, "light colour");
        pass.set_pipeline(gather);
        pass.set_bind_group(0, even, &[]);
        pass.dispatch_workgroups(workgroups(REGION_CELLS as u64), count, 1);
        pass.set_pipeline(waves);
        let lanes = REGION_CELLS as u64 * u64::from(jobs.widest);
        for wave in 0..WAVES {
            pass.set_bind_group(0, group(wave + 1), &[]);
            pass.dispatch_workgroups(workgroups(lanes), count, 1);
        }
        pass.set_pipeline(resolve);
        pass.set_bind_group(0, group(WAVES + 1), &[]);
        pass.dispatch_workgroups(workgroups(u64::from(BRICK_SIDE.pow(3))), count, 1);
        span.end(&mut pass);
    }
    volume.publish(&queue);
}
