use bevy::asset::embedded_asset;
use bevy::core_pipeline::schedule::Core3d;
use bevy::prelude::*;
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};

use mcrs_minecraft_render_frame::{RenderFramePlugin, WorldLightSystems, WorldPass};
use mcrs_minecraft_render_layout::RenderLayoutPlugin;

use crate::gbuffer::DeferredFrameSystems;
use crate::hiz::{fit_hiz, init_hiz};
use crate::lightmap::{LightmapSystems, init_lightmap, write_lightmap};
use crate::pyramid_levels::PyramidLevels;
use crate::reconstruct::write_lighting_uniform;

pub struct RenderDeferredPlugin;

impl Plugin for RenderDeferredPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<RenderFramePlugin>() {
            app.add_plugins(RenderFramePlugin);
        }
        if !app.is_plugin_added::<RenderLayoutPlugin>() {
            app.add_plugins(RenderLayoutPlugin);
        }
        embedded_asset!(app, "shaders/hiz.wesl");

        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_resource::<PyramidLevels>()
            .add_systems(
                RenderStartup,
                (init_lightmap.in_set(LightmapSystems), init_hiz),
            )
            .add_systems(
                Render,
                (
                    write_lightmap
                        .in_set(RenderSystems::Prepare)
                        .after(WorldLightSystems),
                    write_lighting_uniform
                        .in_set(RenderSystems::PrepareBindGroups)
                        .after(DeferredFrameSystems),
                ),
            )
            .add_systems(Core3d, fit_hiz.in_set(WorldPass::Upload));
    }
}
