use std::sync::Arc;

use bevy::core_pipeline::core_3d::{CORE_3D_DEPTH_FORMAT, main_opaque_pass_3d};
use bevy::core_pipeline::schedule::Core3d;
use bevy::ecs::schedule::ScheduleCleanupPolicy;
use bevy::prelude::*;
use bevy::render::extract_resource::ExtractResourcePlugin;
use bevy::render::render_resource::{PipelineCache, TextureFormat};
use bevy::render::renderer::{RenderAdapter, RenderDevice};
use bevy::render::view::ViewDepthStencilTexture;
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};

use mcrs_minecraft_render_deferred::{DeferredFrame, DeferredFrameSystems};
use mcrs_minecraft_render_frame::{
    ImprovedFog, ImprovedTransparency, LightTint, RenderPath, WorldPass, full_path,
};
use mcrs_minecraft_render_layout::RenderLayoutPlugin;
use mcrs_minecraft_render_terrain::{
    Budget, Occlusion, TerrainCullSystems, TerrainStorePlugin, Uploads,
};

use crate::pipeline::DeferredPipelines;
use crate::views::{DebugViews, DeferredViews, SelectedView};
use crate::{name_tag, pass, pipeline, show, world_items, world_text};

const _: () = assert!(matches!(CORE_3D_DEPTH_FORMAT, TextureFormat::Depth32Float));

fn embed_shaders(app: &mut App) {
    if !app.is_plugin_added::<RenderLayoutPlugin>() {
        app.add_plugins(RenderLayoutPlugin);
    }
    bevy::asset::embedded_asset!(app, "shaders/core/greedy.wesl");
    bevy::asset::embedded_asset!(app, "shaders/core/model.wesl");
    bevy::asset::embedded_asset!(app, "shaders/core/show.wesl");
    bevy::asset::embedded_asset!(app, "shaders/core/lighting_pass.wesl");
    bevy::asset::embedded_asset!(app, "shaders/core/gbuffer_views.wesl");
    bevy::asset::embedded_asset!(app, "shaders/core/present.wesl");
}

pub struct TerrainPlugin {
    pub budget: Arc<Budget>,
    pub uploads: Uploads,
}

impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<TerrainStorePlugin>() {
            app.add_plugins(TerrainStorePlugin {
                budget: self.budget.clone(),
                uploads: self.uploads.clone(),
            });
        }
        embed_shaders(app);
        app.add_plugins(world_items::WorldItemsPlugin);
        app.add_plugins(world_text::WorldTextPlugin);
        app.add_plugins(name_tag::NameTagRenderPlugin);

        app.init_resource::<DebugViews>()
            .init_resource::<SelectedView>()
            .add_plugins(ExtractResourcePlugin::<SelectedView>::default());

        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_resource::<pipeline::DeferredPipelines>()
            .configure_sets(Core3d, TerrainCullSystems.run_if(pipeline::frame_ready))
            .add_systems(
                RenderStartup,
                (pipeline::init_shaders, show::init_depth_display),
            )
            .add_systems(
                Render,
                (
                    pass::drop_unused_bins
                        .run_if(pass::has_unused_bins)
                        .in_set(RenderSystems::Prepare),
                    pipeline::prepare_deferred_pipelines.in_set(RenderSystems::Prepare),
                    fit_deferred_frame
                        .in_set(DeferredFrameSystems)
                        .in_set(RenderSystems::PrepareBindGroups),
                ),
            )
            .add_systems(
                Core3d,
                (
                    pass::draw_gbuffer
                        .in_set(WorldPass::Opaque)
                        .run_if(pipeline::frame_ready),
                    pass::draw_gbuffer_second
                        .in_set(WorldPass::OpaqueSecond)
                        .run_if(pipeline::frame_ready)
                        .run_if(full_path),
                    pass::draw_lighting
                        .in_set(WorldPass::Lighting)
                        .run_if(pipeline::frame_ready),
                    pass::draw_forward_deferred
                        .in_set(WorldPass::Forward)
                        .run_if(pipeline::frame_ready)
                        .run_if(pass::draws_forward),
                    pass::present
                        .in_set(WorldPass::Forward)
                        .after(pass::draw_forward_deferred)
                        .run_if(pipeline::frame_ready),
                ),
            );
        if let Err(error) = render_app.remove_systems_in_set(
            Core3d,
            main_opaque_pass_3d,
            ScheduleCleanupPolicy::RemoveSystemsOnly,
        ) {
            error!("bevy's opaque pass stays in the 3d core pipeline: {error}");
        }
    }

    fn finish(&self, app: &mut App) {
        let world = app.world();
        let full = match (
            world.get_resource::<RenderDevice>(),
            world.get_resource::<RenderAdapter>(),
        ) {
            (Some(device), Some(adapter)) => RenderPath::of(device, adapter).is_full(),
            _ => false,
        };
        let occlusion = world.resource::<Occlusion>().0 && full;
        let mut views = app.world_mut().resource_mut::<DebugViews>();
        let deferred = DeferredViews::register(&mut views, occlusion);
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.insert_resource(deferred);
        }
    }
}

fn fit_deferred_frame(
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
