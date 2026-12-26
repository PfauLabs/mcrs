use bevy_app::{App, Plugin};
use bevy_ecs::prelude::*;
use bevy_state::prelude::OnEnter;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_engine_dimension::{
    DimDespawnQueue, DimDespawnRequest, DimensionList, DimensionPlugins,
};
use mcrs_minecraft_engine_dimensions::{
    DimSpawnEnqueue, DimSpawnMode, DimSpawnQueue, DimSpawnRequest, DimensionGenerators,
    DimensionStorage, SavedStartList,
};
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_save::Autosave;
use tracing::{debug, info, warn};

use crate::birth_clock::BirthClockPlugin;
use crate::game_pause_host_plugin::GamePauseHostPlugin;
use crate::op_list_host_plugin::OpListHostPlugin;
use crate::server_state_host_plugin::ServerStateHostPlugin;
use crate::world_clock_host_plugin::WorldClockHostPlugin;
use crate::world_state::WorldStatePlugin;
use mcrs_minecraft_engine_cells::{DimCellsPlugin, DimSubAppHandle, OpenListedDimensions};

pub struct CoordinatorPlugin;

impl Plugin for CoordinatorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DimSpawnQueue>();
        app.init_resource::<DimDespawnQueue>();
        app.add_plugins(DimCellsPlugin);
        app.add_observer(
            |trigger: On<Remove<DimSubAppHandle>>, mut queue: ResMut<DimDespawnQueue>| {
                queue
                    .0
                    .push(DimDespawnRequest::Label(trigger.event().entity));
            },
        );
        app.add_plugins((
            WorldClockHostPlugin,
            BirthClockPlugin,
            OpListHostPlugin,
            ServerStateHostPlugin,
            WorldStatePlugin,
            GamePauseHostPlugin,
        ));
        app.add_systems(
            OnEnter(AppState::Playing),
            enqueue_dim_spawns.in_set(DimSpawnEnqueue),
        );
    }
}

pub fn enqueue_dim_spawns(
    dimensions: Res<DimensionList>,
    generators: Res<DimensionGenerators>,
    seed: Option<Res<WorldSeed>>,
    mut spawn_queue: ResMut<DimSpawnQueue>,
    (plugins, saved): (Option<Res<DimensionPlugins>>, Option<Res<SavedStartList>>),
    mut listed: MessageWriter<OpenListedDimensions>,
    mut already_enqueued: Local<bool>,
) {
    if *already_enqueued {
        return;
    }
    let mut unknown: Vec<_> = plugins
        .iter()
        .flat_map(|plugins| plugins.dimensions())
        .filter(|dimension| !dimensions.iter().any(|(key, _)| key == *dimension))
        .collect();
    unknown.sort_unstable_by_key(|dimension| dimension.as_str());
    unknown.dedup();
    for dimension in unknown {
        warn!(
            %dimension,
            "a plugin is added to a dimension that the world does not spawn at start; it gets the plugin only if it spawns later"
        );
    }

    debug!(
        dimension_count = dimensions.len(),
        "Enqueueing dimension spawn requests"
    );

    let seed = seed.as_deref().copied().unwrap_or_default().0.cast_signed();
    for (dimension_key, entry) in generators.iter(&dimensions) {
        debug!(
            dimension_key = %dimension_key,
            dimension_type = entry.dimension_type.number(),
            "Enqueueing dimension spawn request"
        );

        spawn_queue.0.push(DimSpawnRequest {
            dimension: dimension_key.clone(),
            recipe: entry.recipe(seed),
            storage: DimensionStorage::World,
            autosave: saved
                .as_ref()
                .and_then(|saved| saved.0.get(dimension_key))
                .map_or(Autosave::On, |saved| saved.autosave),
            mode: DimSpawnMode::BeforeNextTick,
        });
    }

    listed.write(OpenListedDimensions);
    *already_enqueued = true;
    info!(
        dimension_count = dimensions.len(),
        "All dimensions enqueued"
    );
}
