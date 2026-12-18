use bevy::asset::embedded_asset;
use bevy::core_pipeline::schedule::Core3d;
use bevy::prelude::*;
use bevy::render::{ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use mcrs_minecraft_render_frame::{RenderFramePlugin, WorldFrameViewSystems, WorldPass};
use mcrs_minecraft_render_layout::RenderLayoutPlugin;

use crate::pass::{
    ViewmodelPass, draw_viewmodel, draw_world_held_items, init_viewmodel_pass, prepare_viewmodel,
    prepare_viewmodel_bind_groups,
};
use crate::state::{
    ViewmodelState, WorldHeldItems, extract_viewmodel_state, extract_world_held_items,
};

pub struct ViewmodelPlugin;

impl Plugin for ViewmodelPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<RenderFramePlugin>() {
            app.add_plugins(RenderFramePlugin);
        }
        if !app.is_plugin_added::<RenderLayoutPlugin>() {
            app.add_plugins(RenderLayoutPlugin);
        }
        embedded_asset!(app, "shaders/viewmodel_arm.wesl");
        embedded_asset!(app, "shaders/viewmodel_item.wesl");
        embedded_asset!(app, "shaders/viewmodel_special.wesl");

        app.init_resource::<ViewmodelState>()
            .init_resource::<WorldHeldItems>();

        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_resource::<ViewmodelState>()
            .init_resource::<WorldHeldItems>()
            .add_systems(RenderStartup, init_viewmodel_pass)
            .add_systems(
                ExtractSchedule,
                (extract_viewmodel_state, extract_world_held_items),
            )
            .add_systems(
                Render,
                (
                    prepare_viewmodel
                        .in_set(RenderSystems::Prepare)
                        .after(WorldFrameViewSystems)
                        .run_if(resource_exists::<ViewmodelPass>),
                    prepare_viewmodel_bind_groups
                        .in_set(RenderSystems::PrepareBindGroups)
                        .run_if(resource_exists::<ViewmodelPass>),
                ),
            )
            .add_systems(
                Core3d,
                (
                    draw_world_held_items.in_set(WorldPass::Overlay),
                    draw_viewmodel.in_set(WorldPass::ViewModel),
                ),
            );
    }
}
