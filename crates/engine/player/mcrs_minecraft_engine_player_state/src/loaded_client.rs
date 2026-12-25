use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::any_with_component;
use bevy_ecs::system::{Commands, Query, Res};
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_damage::Health;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_session::{Owner, SentChunkView};
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPlayerLoaded;

use crate::teleport::{ColumnLandings, TeleportSync};

pub struct LoadedClientPlugin;

impl Plugin for LoadedClientPlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) = app.try_register_required_components::<Player, UnloadedClient>() {
            tracing::error!("a player does not require its loaded client state: {error}");
        }
        app.init_resource::<GameTime>();
        app.add_observer(on_player_loaded);
        app.add_systems(
            FixedUpdate,
            tick_loaded_clients
                .run_if(any_with_component::<UnloadedClient>)
                .in_set(TickSet::ClientInput),
        );
    }
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(storage = "SparseSet")]
pub struct UnloadedClient(u8);

impl UnloadedClient {
    pub const FALLBACK_TICKS: u8 = 60;

    pub fn tick(&mut self) -> bool {
        self.0 = self.0.saturating_add(1);
        self.0 >= Self::FALLBACK_TICKS
    }
}

fn on_player_loaded(
    received: On<Received<ServerboundPlayerLoaded>>,
    players: Query<Option<&Health>, (With<Owner>, With<UnloadedClient>)>,
    mut commands: Commands,
) {
    if received.packet().is_none() {
        return;
    }
    if let Ok(health) = players.get(received.entity)
        && health.is_none_or(Health::has_health)
    {
        commands.entity(received.entity).remove::<UnloadedClient>();
    }
}

type LoadingPlayer = (
    Entity,
    &'static Owner,
    &'static mut UnloadedClient,
    Option<&'static Health>,
    Option<(
        &'static mut TeleportSync,
        &'static Transform,
        &'static SentChunkView,
    )>,
);

fn tick_loaded_clients(
    mut players: Query<LoadingPlayer>,
    time: Res<GameTime>,
    mut landings: ColumnLandings,
    mut commands: Commands,
) {
    for (entity, &Owner(session), mut unloaded, health, place) in &mut players {
        if !health.is_none_or(Health::has_health) || !unloaded.tick() {
            continue;
        }
        commands.entity(entity).remove::<UnloadedClient>();
        if let Some((mut sync, transform, SentChunkView(Some(_)))) = place {
            landings.land_with_column(session, &mut sync, *transform, *time);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;
    use bevy_ecs::message::Messages;
    use bevy_time::{TimePlugin, TimeUpdateStrategy};
    use bytes::Bytes;
    use mcrs_minecraft_engine_bus::PlayerLanding;
    use mcrs_minecraft_engine_session::{ChunkTrackingView, PlayerSession};

    #[test]
    fn a_client_that_never_reports_its_load_lands_with_its_column() {
        let mut app = App::new();
        app.add_plugins((TimePlugin, LoadedClientPlugin))
            .add_message::<PlayerLanding>()
            .insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
        app.update();
        let player = app
            .world_mut()
            .spawn((
                Player,
                Owner(PlayerSession(1)),
                Transform::default(),
                TeleportSync::default(),
                SentChunkView(Some(ChunkTrackingView::default())),
            ))
            .id();
        let mut landings = Vec::new();
        for _ in 0..=UnloadedClient::FALLBACK_TICKS {
            app.update();
            let mut messages = app.world_mut().resource_mut::<Messages<PlayerLanding>>();
            landings.extend(
                messages
                    .drain()
                    .map(|landing| landing.position.teleport_id.0),
            );
        }
        let pending = app.world().get::<TeleportSync>(player).unwrap().pending();
        assert_eq!(landings, [1], "TP-CONFIRM-DST-004");
        assert_eq!(pending.map(|pending| pending.id), Some(1));
    }

    #[test]
    fn loaded_client_loads_on_packet_or_60_tick_fallback_and_rejects_malformed_packet() {
        let mut app = App::new();
        app.add_plugins((TimePlugin, LoadedClientPlugin))
            .add_message::<PlayerLanding>()
            .insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
        app.update();
        let by_ticks = app
            .world_mut()
            .spawn((Player, Owner(PlayerSession(1))))
            .id();
        let by_packet = app
            .world_mut()
            .spawn((Player, Owner(PlayerSession(2))))
            .id();
        assert!(
            app.world().get::<UnloadedClient>(by_ticks).is_some(),
            "a freshly spawned player waits to load"
        );

        app.world_mut()
            .trigger(Received::<ServerboundPlayerLoaded>::new(
                by_packet,
                Bytes::from_static(b"extra"),
            ));
        app.world_mut().flush();
        assert!(
            app.world().get::<UnloadedClient>(by_packet).is_some(),
            "malformed ServerboundPlayerLoaded must not mark client loaded"
        );

        app.world_mut()
            .trigger(Received::<ServerboundPlayerLoaded>::new(
                by_packet,
                Bytes::new(),
            ));
        app.world_mut().flush();
        assert!(
            app.world().get::<UnloadedClient>(by_packet).is_none(),
            "valid ServerboundPlayerLoaded immediately removes UnloadedClient"
        );

        for _ in 0..59 {
            app.update();
            assert!(
                app.world().get::<UnloadedClient>(by_ticks).is_some(),
                "client stays unloaded before tick 60"
            );
        }
        app.update();
        assert!(
            app.world().get::<UnloadedClient>(by_ticks).is_none(),
            "client loads at tick 60 fallback"
        );
    }
}
