use crate::arrivals::{self, Arrivals};
use crate::block_prediction::BlockPredictions;
use crate::client_sections::ClientSectionsPlugin;
use crate::column_store::ColumnStore;
use crate::settle_columns::{columns_unsettled, settle_columns};
use bevy::app::{App, Plugin, Update};
use bevy::ecs::prelude::{IntoScheduleConfigs, ResMut};
use bevy::ecs::schedule::SystemSet;
use mcrs_minecraft_client_column::UnlitColumnLight;
use mcrs_minecraft_client_connection::{ClientNetworkSystems, ConnectionEnded, DeferredRows};
use mcrs_minecraft_client_session::{PlayerViewPlugin, SessionSet, session_boundary};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundLevelChunkWithLight;

#[derive(Default)]
pub struct ColumnCachePlugin {
    pub unlit_light: UnlitColumnLight,
}

impl Plugin for ColumnCachePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ColumnStore>()
            .add_message::<ConnectionEnded>();
        app.world_mut()
            .resource_mut::<ColumnStore>()
            .set_unlit_light(self.unlit_light);
        app.init_resource::<Arrivals>();
        app.init_resource::<BlockPredictions>();
        if !app.is_plugin_added::<ClientSectionsPlugin>() {
            app.add_plugins(ClientSectionsPlugin);
        }
        if !app.is_plugin_added::<PlayerViewPlugin>() {
            app.add_plugins(PlayerViewPlugin);
        }
        app.add_observer(arrivals::on_enter_dimension);
        app.add_observer(arrivals::on_level_chunk);
        app.add_observer(arrivals::on_chunks_biomes);
        app.add_observer(arrivals::on_light_update);
        app.add_observer(arrivals::on_block_update);
        app.add_observer(arrivals::on_block_entity_data);
        app.add_observer(arrivals::on_section_blocks_update);
        app.add_observer(arrivals::on_block_changed_ack);
        app.add_observer(arrivals::on_forget);
        app.add_observer(arrivals::on_view_change);
        app.add_observer(arrivals::on_batch_start);
        app.add_observer(arrivals::on_batch_finished);
        app.world_mut()
            .get_resource_or_init::<DeferredRows>()
            .defer::<ClientboundLevelChunkWithLight<'static>>();
        app.configure_sets(
            Update,
            (
                ClientTerrainSet::Settle
                    .after(ClientNetworkSystems::Receive)
                    .before(ClientNetworkSystems::Flush),
                ClientTerrainSet::Build.after(ClientTerrainSet::Settle),
            ),
        );
        app.add_systems(
            Update,
            (
                clear_columns
                    .in_set(SessionSet::Clear)
                    .before(settle_columns)
                    .run_if(session_boundary),
                settle_columns
                    .run_if(columns_unsettled)
                    .in_set(ClientTerrainSet::Settle),
            ),
        );
    }
}

fn clear_columns(
    mut store: ResMut<ColumnStore>,
    mut arrivals: ResMut<Arrivals>,
    mut predictions: ResMut<BlockPredictions>,
) {
    if !store.holds_nothing() {
        store.clear();
    }
    predictions.clear();
    if !arrivals.holds_nothing() {
        arrivals.clear();
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClientTerrainSet {
    Settle,
    Build,
}
