use std::sync::Arc;

use bevy::core_pipeline::schedule::Core3d;
use bevy::prelude::*;
use bevy::render::extract_resource::ExtractResourcePlugin;
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};

use mcrs_minecraft_render_deferred::{LightmapSystems, RenderDeferredPlugin};
use mcrs_minecraft_render_frame::{RenderFramePlugin, WorldFrameViewSystems, WorldPass, full_path};
use mcrs_minecraft_render_layout::RenderLayoutPlugin;
use mcrs_minecraft_render_sprites::{RenderSpritesPlugin, SpritesSystems};

use crate::budget::{Budget, TerrainBudget};
use crate::cull::TerrainCullSystems;
use crate::draw_mask::DrawMask;
use crate::stats::FrameCounts;
use crate::terrain::{
    Occlusion, QuadCull, RenderDistance, WorldFog, build_occlusion, cull_frame, init_terrain,
    write_camera, write_pyramid_levels,
};
use crate::upload::{Uploads, upload_frame};

pub struct TerrainStorePlugin {
    pub budget: Arc<Budget>,
    pub uploads: Uploads,
}

impl Plugin for TerrainStorePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<RenderFramePlugin>() {
            app.add_plugins(RenderFramePlugin);
        }
        if !app.is_plugin_added::<RenderLayoutPlugin>() {
            app.add_plugins(RenderLayoutPlugin);
        }
        bevy::asset::embedded_asset!(app, "shaders/cull.wesl");
        if !app.is_plugin_added::<RenderDeferredPlugin>() {
            app.add_plugins(RenderDeferredPlugin);
        }
        if !app.is_plugin_added::<RenderSpritesPlugin>() {
            app.add_plugins(RenderSpritesPlugin {
                budget: self.budget.sprites,
            });
        }

        app.init_resource::<Occlusion>()
            .init_resource::<QuadCull>()
            .init_resource::<RenderDistance>()
            .init_resource::<WorldFog>()
            .init_resource::<DrawMask>()
            .add_plugins(ExtractResourcePlugin::<Occlusion>::default())
            .add_plugins(ExtractResourcePlugin::<QuadCull>::default())
            .add_plugins(ExtractResourcePlugin::<RenderDistance>::default())
            .add_plugins(ExtractResourcePlugin::<WorldFog>::default())
            .add_plugins(ExtractResourcePlugin::<DrawMask>::default());

        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .insert_resource(TerrainBudget(self.budget.clone()))
            .insert_resource(self.uploads.clone())
            .init_resource::<FrameCounts>()
            .add_systems(
                RenderStartup,
                init_terrain.after(SpritesSystems).after(LightmapSystems),
            )
            .add_systems(
                Render,
                write_camera
                    .after(WorldFrameViewSystems)
                    .in_set(RenderSystems::Prepare),
            )
            .add_systems(
                Core3d,
                (
                    upload_frame.in_set(WorldPass::Upload),
                    write_pyramid_levels
                        .after(WorldPass::Upload)
                        .before(WorldPass::Cull),
                    cull_frame
                        .in_set(WorldPass::Cull)
                        .in_set(TerrainCullSystems)
                        .run_if(full_path),
                    build_occlusion
                        .in_set(WorldPass::Occlusion)
                        .in_set(TerrainCullSystems)
                        .run_if(full_path),
                ),
            );
    }
}
