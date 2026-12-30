use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Commands, Entity, Query, ResMut, With, Without};
use mcrs_engine_tile_delta::{EntityEvent, ViewerId};
use mcrs_minecraft_engine_dimension::{DimensionTypeConfig, InDimension};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_health::Dying;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::{GameProfile, HiddenBy, TileEvents};
use mcrs_minecraft_entity_key::{EntityId, TileKey};
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_replication::{AttributeState, PlayerData, PlayerSpawn};

use crate::player_entries::PlayerEntries;
use crate::player_listing::{sight, spawn_profile};
use crate::publish_player_tiles::{pose, publish_visibility, visibility};
use crate::replicated::{Replicated, Visibility};

pub(crate) type UnreplicatedPlayer = (With<Player>, Without<Replicated>);

pub(crate) fn publish_player_spawns(
    players: Query<
        (
            Entity,
            &Owner,
            &Transform,
            &InDimension,
            Option<&GameProfile>,
            Option<&Dying>,
            Option<&HiddenBy>,
        ),
        UnreplicatedPlayer,
    >,
    dimensions: Query<(), With<DimensionTypeConfig>>,
    mut entries: PlayerEntries,
    mut events: ResMut<TileEvents>,
    mut commands: Commands,
) {
    for (player, &Owner(session), transform, dimension, profile, dying, hidden_by) in &players {
        if !dimensions.contains(dimension.0) {
            continue;
        }
        let Some(held) = entries.held_by_viewers(player) else {
            continue;
        };
        let tile = TileKey::at(transform.translation);
        let id = player_entity_id(session);
        let visibility = visibility(hidden_by, dying);
        let sight = sight(hidden_by);
        events.push(
            tile,
            id,
            EntityEvent::Spawn(
                PlayerData::Spawn(PlayerSpawn {
                    viewer: ViewerId(session.0),
                    uuid: profile.map_or(Uuid::nil(), |profile| profile.id),
                    pose: pose(transform),
                    spawn_profile: spawn_profile(sight.listing(), profile),
                    held,
                })
                .into(),
            ),
        );
        commands.entity(player).try_insert(Replicated {
            id,
            tile,
            visibility,
            sight,
            position: transform.translation,
        });
    }
}

pub(crate) fn publish_first_state(
    spawned: On<Add<Replicated>>,
    players: Query<(&Replicated, Option<&Attributes>), With<Player>>,
    mut events: ResMut<TileEvents>,
) {
    let Ok((replicated, attributes)) = players.get(spawned.entity) else {
        return;
    };
    let &Replicated {
        id,
        tile,
        visibility,
        ..
    } = replicated;
    for state in attributes.into_iter().flat_map(stored_attributes) {
        events.push(
            tile,
            id,
            EntityEvent::Data(PlayerData::Attribute(state).into()),
        );
    }
    if visibility == Visibility::Hidden {
        publish_visibility(&mut events, tile, id, visibility);
    }
}

fn player_entity_id(session: PlayerSession) -> EntityId {
    EntityId(player_network_id(session).cast_unsigned())
}

fn stored_attributes(attributes: &Attributes) -> impl Iterator<Item = AttributeState> {
    attributes
        .instances()
        .set()
        .instances()
        .filter(|instance| instance.attribute().definition().syncable)
        .map(|instance| AttributeState {
            attribute: instance.attribute(),
            instance: Some(instance.clone()),
        })
}
