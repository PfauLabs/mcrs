use bevy_ecs::prelude::{Commands, Entity, Local, Query, Res, ResMut, With, Without};
use bevy_ecs::world::FilteredEntityRef;
use mcrs_engine_tile_delta::{EntityEvent, ViewerId};
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_dimension::{DimensionTypeConfig, InDimension};
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_entity_data::EntryTable;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::{GameProfile, HiddenBy, TileEvents};
use mcrs_minecraft_entity_key::{EntityId, TileKey};
use mcrs_minecraft_item_registries::registry_names::ListedNames;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_replication::{AttributeState, PlayerData, PlayerSpawn};

use crate::player_listing::{sight, spawn_profile};
use crate::publish_player_data::held_by_viewers;
use crate::publish_player_entries::EntrySources;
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
            Option<&Attributes>,
            Option<&Dying>,
            Option<&HiddenBy>,
            EntrySources,
        ),
        UnreplicatedPlayer,
    >,
    held: Query<FilteredEntityRef, UnreplicatedPlayer>,
    dimensions: Query<(), With<DimensionTypeConfig>>,
    mut events: ResMut<TileEvents>,
    table: Res<EntryTable>,
    listed: ListedNames,
    mut scratch: Local<Vec<u8>>,
    mut commands: Commands,
) {
    for (
        player,
        &Owner(session),
        transform,
        dimension,
        profile,
        attributes,
        dying,
        hidden_by,
        sources,
    ) in &players
    {
        if !dimensions.contains(dimension.0) {
            continue;
        }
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
                    attributes: attributes.map(stored_attributes).unwrap_or_default(),
                    entries: sources.entries(),
                    held: held
                        .get(player)
                        .map(|player| held_by_viewers(&table, &player, &listed, &mut scratch))
                        .unwrap_or_default(),
                })
                .into(),
            ),
        );
        if visibility == Visibility::Hidden {
            publish_visibility(&mut events, tile, id, visibility);
        }
        commands.entity(player).insert(Replicated {
            id,
            tile,
            visibility,
            sight,
        });
    }
}

fn player_entity_id(session: PlayerSession) -> EntityId {
    EntityId(player_network_id(session).cast_unsigned())
}

fn stored_attributes(attributes: &Attributes) -> Vec<AttributeState> {
    attributes
        .instances()
        .set()
        .instances()
        .filter(|instance| instance.attribute().definition().syncable)
        .map(|instance| AttributeState {
            attribute: instance.attribute(),
            instance: Some(instance.clone()),
        })
        .collect()
}
