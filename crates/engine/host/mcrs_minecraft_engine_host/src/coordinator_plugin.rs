use bevy_app::{App, Plugin};
use bevy_ecs::prelude::*;
use bevy_state::prelude::OnEnter;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_engine_dimension::DimensionPlugins;
use mcrs_minecraft_engine_dimensions::StartList;
use tracing::warn;

use crate::birth_clock::BirthClockPlugin;
use crate::game_pause_host_plugin::GamePauseHostPlugin;
use crate::op_list_host_plugin::OpListHostPlugin;
use crate::server_state_host_plugin::ServerStateHostPlugin;
use crate::world_clock_host_plugin::WorldClockHostPlugin;
use crate::world_state::WorldStatePlugin;
use mcrs_minecraft_engine_cells::{DimCellsPlugin, OpenListedDimensions};

pub struct CoordinatorPlugin;

impl Plugin for CoordinatorPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(DimCellsPlugin);
        app.add_plugins((
            WorldClockHostPlugin,
            BirthClockPlugin,
            OpListHostPlugin,
            ServerStateHostPlugin,
            WorldStatePlugin,
            GamePauseHostPlugin,
        ));
        app.add_systems(OnEnter(AppState::Playing), open_start_list.run_if(run_once));
    }
}

fn open_start_list(
    start_list: Res<StartList>,
    plugins: Option<Res<DimensionPlugins>>,
    mut listed: MessageWriter<OpenListedDimensions>,
) {
    let mut unknown: Vec<_> = plugins
        .iter()
        .flat_map(|plugins| plugins.dimensions())
        .filter(|dimension| start_list.find(dimension).is_none())
        .collect();
    unknown.sort_unstable_by_key(|dimension| dimension.as_str());
    unknown.dedup();
    for dimension in unknown {
        warn!(
            %dimension,
            "a plugin is added to a dimension that the world does not spawn at start; it gets the plugin only if it spawns later"
        );
    }
    listed.write(OpenListedDimensions);
}
