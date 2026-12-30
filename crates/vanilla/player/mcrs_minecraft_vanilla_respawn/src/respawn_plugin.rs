use bevy_app::{App, FixedPreUpdate, FixedUpdate, Plugin, Update};
use bevy_ecs::schedule::common_conditions::{any_with_component, on_message};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemCondition};
use mcrs_minecraft_engine_block::{BlockSimulationSet, FallStartSet};
use mcrs_minecraft_engine_channel::{ChooseSpawn, PrepareJoin};
use mcrs_minecraft_engine_column_lifecycle::ColumnTicketSet;
use mcrs_minecraft_engine_damage::DamageSet;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_health::RespawnRequest;
use mcrs_minecraft_engine_player_flow::{EnterLevelSet, InboundPlayerSpawnSet};
use mcrs_minecraft_engine_player_state::EnterLevel;
use mcrs_minecraft_engine_shared::{DimInboxDrain, InboundPlayerDespawn};
use mcrs_minecraft_engine_tick::TickSet;

use crate::first_spawn::{FirstSpawnSearch, begin_first_spawn_search, search_first_spawn};
use crate::pending_spawn_search::{
    PendingSpawnSearch, SearchedSpawn, cancel_spawn_search, finish_spawn_searches,
    hold_searched_spawn, search_for_arrivals,
};
use crate::prepare_joins::{
    JoinDistance, JoinPreparation, begin_preparations, cancel_preparations, keep_spawn_resident,
    load_preparations, place_preparations, release_entered, spawn_site_changed,
};
use crate::request_respawns::request_respawns;
use crate::respawn_command::{RespawnCommand, on_client_command};
use crate::spawn_residency::SpawnResidency;

const MAX_JOIN_DISTANCE: u8 = 32;

#[derive(Clone)]
pub(crate) struct RespawnPlugin {
    pub(crate) join_distance: u8,
    pub(crate) residency: SpawnResidency,
}

impl Plugin for RespawnPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameRules>();
        if self.residency == SpawnResidency::Resident {
            app.add_systems(
                Update,
                keep_spawn_resident
                    .run_if(spawn_site_changed)
                    .before(InboundPlayerSpawnSet),
            );
        }
        app.insert_resource(JoinDistance(self.join_distance.min(MAX_JOIN_DISTANCE)))
            .add_message::<PrepareJoin>()
            .add_message::<ChooseSpawn>()
            .add_message::<RespawnCommand>()
            .add_message::<RespawnRequest>()
            .add_observer(on_client_command)
            .add_observer(cancel_spawn_search)
            .add_message::<EnterLevel>()
            .add_systems(
                FixedPreUpdate,
                search_for_arrivals
                    .run_if(on_message::<EnterLevel>)
                    .in_set(DimInboxDrain::After)
                    .after(InboundPlayerSpawnSet)
                    .before(EnterLevelSet),
            )
            .add_systems(
                Update,
                (
                    begin_first_spawn_search.run_if(on_message::<ChooseSpawn>),
                    search_first_spawn.run_if(any_with_component::<FirstSpawnSearch>),
                )
                    .chain()
                    .before(begin_preparations),
            )
            .add_systems(
                Update,
                (
                    begin_preparations.run_if(on_message::<PrepareJoin>),
                    cancel_preparations.run_if(on_message::<InboundPlayerDespawn>),
                    place_preparations.run_if(any_with_component::<JoinPreparation>),
                    load_preparations.run_if(any_with_component::<JoinPreparation>),
                )
                    .chain()
                    .before(InboundPlayerSpawnSet),
            )
            .add_systems(
                FixedUpdate,
                release_entered
                    .run_if(any_with_component::<JoinPreparation>)
                    .in_set(TickSet::Project)
                    .after(ColumnTicketSet),
            )
            .add_systems(
                FixedUpdate,
                (
                    hold_searched_spawn.run_if(
                        any_with_component::<PendingSpawnSearch>
                            .or_else(any_with_component::<SearchedSpawn>),
                    ),
                    finish_spawn_searches.run_if(any_with_component::<PendingSpawnSearch>),
                    request_respawns.run_if(on_message::<RespawnCommand>),
                )
                    .chain_ignore_deferred()
                    .in_set(TickSet::WorldWrite)
                    .after_ignore_deferred(BlockSimulationSet)
                    .before_ignore_deferred(FallStartSet)
                    .before_ignore_deferred(DamageSet::Collect),
            );
    }
}
