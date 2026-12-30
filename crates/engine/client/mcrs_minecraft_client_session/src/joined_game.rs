use crate::session::LevelChunksLoad;
use bevy::prelude::*;
use mcrs_minecraft_client_connection::{ConnectionEnd, close_connection_later};
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_dimension_environment::environment::WeatherLevel;
use mcrs_minecraft_dimension_key::registry_keys::{Dimension, DimensionType};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol_clientbound::clientbound::{ClientboundLogin, ClientboundRespawn};
use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;
use mcrs_minecraft_registries::{CurrentRegistries, Namer, Registries};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_resource_id::Id;

#[derive(Component, Clone, Debug)]
pub struct JoinedGame {
    pub player_id: i32,
    pub dimensions: Vec<ResourceKeyBuf<Dimension>>,
}

#[derive(Component, Clone, Debug, PartialEq)]
pub struct CurrentDimension {
    pub key: ResourceKeyBuf<Dimension>,
    pub dimension_type: Id<DimensionType>,
    pub is_flat: bool,
}

impl CurrentDimension {
    #[must_use]
    pub fn dimension_type_in<'a>(
        &self,
        registries: &'a Registries,
    ) -> Option<&'a DimensionTypeFile> {
        let dimension_types = registries.registry::<DimensionTypeFile>()?;
        dimension_types.get(Id::checked(
            self.dimension_type.number(),
            dimension_types.len(),
        )?)
    }
}

#[derive(Component, Clone, Debug)]
pub struct JoinSettings {
    pub hardcore: bool,
    pub show_death_screen: bool,
    pub spawn: PlayerSpawnInfo,
}

#[derive(Bundle)]
pub(crate) struct PlayPhase {
    joined: JoinedGame,
    settings: JoinSettings,
    dimension: CurrentDimension,
    weather: WeatherLevel,
    chunks: LevelChunksLoad,
}

impl CurrentDimension {
    pub(crate) fn of(spawn: &PlayerSpawnInfo) -> Self {
        CurrentDimension {
            key: spawn.dimension.clone(),
            dimension_type: spawn.dimension_type_id,
            is_flat: spawn.is_flat,
        }
    }
}

pub struct JoinedGamePlugin;

impl Plugin for JoinedGamePlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(on_login).add_observer(on_respawn);
    }
}

fn in_session(registries: Option<&CurrentRegistries>, spawn: &PlayerSpawnInfo) -> bool {
    registries
        .is_some_and(|registries| Namer::name(&**registries, spawn.dimension_type_id).is_some())
}

fn refuse(
    mut commands: Commands,
    connection: Entity,
    packet: &'static str,
    spawn: &PlayerSpawnInfo,
) {
    close_connection_later(
        commands.reborrow(),
        connection,
        ConnectionEnd::PacketError {
            packet,
            cause: format!(
                "dimension type {} is not an entry of the session registries",
                spawn.dimension_type_id.number()
            ),
        },
    );
}

fn on_login(
    event: On<Received<ClientboundLogin>>,
    registries: Option<Res<CurrentRegistries>>,
    mut commands: Commands,
) {
    let Some(login) = event.packet() else {
        return;
    };
    if !in_session(registries.as_deref(), &login.player_spawn_info) {
        refuse(
            commands,
            event.entity,
            ClientboundLogin::NAME,
            &login.player_spawn_info,
        );
        return;
    }
    commands.entity(event.entity).insert(PlayPhase {
        joined: JoinedGame {
            player_id: login.player_id,
            dimensions: login.dimensions,
        },
        dimension: CurrentDimension::of(&login.player_spawn_info),
        weather: WeatherLevel::default(),
        chunks: LevelChunksLoad::default(),
        settings: JoinSettings {
            hardcore: login.hardcore,
            show_death_screen: login.show_death_screen,
            spawn: login.player_spawn_info,
        },
    });
}

fn on_respawn(
    event: On<Received<ClientboundRespawn>>,
    registries: Option<Res<CurrentRegistries>>,
    current: Query<&CurrentDimension>,
    mut commands: Commands,
) {
    let Some(respawn) = event.packet() else {
        return;
    };
    if !in_session(registries.as_deref(), &respawn.player_spawn_info) {
        refuse(
            commands,
            event.entity,
            ClientboundRespawn::NAME,
            &respawn.player_spawn_info,
        );
        return;
    }
    let target = CurrentDimension::of(&respawn.player_spawn_info);
    if current
        .get(event.entity)
        .is_ok_and(|current| current.key == target.key)
    {
        return;
    }
    commands
        .entity(event.entity)
        .insert((target, WeatherLevel::default()));
}
