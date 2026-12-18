use bevy::asset::embedded_asset;
use bevy::core_pipeline::schedule::Core3d;
use bevy::prelude::*;
use bevy::render::{ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_render_frame::{RenderFramePlugin, WorldFrameViewSystems, WorldPass};
use mcrs_minecraft_render_layout::RenderLayoutPlugin;

use crate::climate::{BiomeClimateTable, sync_biome_climate};
use crate::lightning::{LightningState, tick_lightning, track_lightning_entities};
use crate::roofs::Roofs;
use crate::weather_render::{
    PreparedWeather, WeatherPass, build_weather_geometry, draw_weather, extract_weather,
    init_weather_pass, prepare_weather, prepare_weather_bind_groups,
};

pub struct WeatherRenderPlugin;

impl Plugin for WeatherRenderPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<RenderFramePlugin>() {
            app.add_plugins(RenderFramePlugin);
        }
        if !app.is_plugin_added::<RenderLayoutPlugin>() {
            app.add_plugins(RenderLayoutPlugin);
        }
        embedded_asset!(app, "shaders/weather.wesl");
        embedded_asset!(app, "shaders/lightning.wesl");

        app.init_resource::<BiomeClimateTable>()
            .init_resource::<Roofs>()
            .init_resource::<LightningState>()
            .init_resource::<PreparedWeather>()
            .add_systems(
                Update,
                (
                    sync_biome_climate.run_if(resource_exists_and_changed::<CurrentRegistries>),
                    track_lightning_entities,
                    tick_lightning,
                ),
            )
            .add_systems(
                PostUpdate,
                build_weather_geometry.after(TransformSystems::Propagate),
            );

        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .add_systems(RenderStartup, init_weather_pass)
            .add_systems(ExtractSchedule, extract_weather)
            .add_systems(
                Render,
                (
                    prepare_weather
                        .in_set(RenderSystems::Prepare)
                        .after(WorldFrameViewSystems)
                        .run_if(resource_exists::<WeatherPass>),
                    prepare_weather_bind_groups
                        .in_set(RenderSystems::PrepareBindGroups)
                        .run_if(resource_exists::<WeatherPass>),
                ),
            )
            .add_systems(Core3d, draw_weather.in_set(WorldPass::ForwardWeather));
    }
}
