use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Commands, DetectChanges, Entity, Populated, Query, Ref, ResMut, With};
use mcrs_engine_tile_delta::{EntityEvent, ViewerId};
use mcrs_minecraft_damage::Air;
use mcrs_minecraft_engine_damage::{Dying, Health};
use mcrs_minecraft_engine_dimension::{DimensionTypeConfig, InDimension};
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_entity_key::{EntityId, TileKey};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_replication::{AttributeState, MobSignal, PlayerData, PlayerSpawn, Pose};

use crate::player_listing::{sight, spawn_profile};
use crate::publish_pose::pose_entries;
use crate::replicated::{Replicated, Visibility};
use mcrs_minecraft_engine_player_state::{
    ClientInfo, PlayerSprinting, ShiftKey, player_network_id,
};
use mcrs_minecraft_engine_shared::{GameProfile, HiddenBy, TileEvents};

#[must_use]
pub fn player_entity_id(session: PlayerSession) -> EntityId {
    EntityId(u64::from(player_network_id(session) as u32))
}

fn pose(transform: &Transform) -> Pose {
    Pose {
        position: transform.translation,
        look: transform.rotation.into(),
    }
}

#[cfg_attr(
    feature = "telemetry-tracy",
    tracing::instrument(name = "aoi::publish_player_tiles", skip_all)
)]
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "allocates only when a player first enters replication: a copy of the attributes and, for an unlisted player, of the profile for the spawn data"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(3))]
pub fn publish_player_tiles(
    mut events: ResMut<TileEvents>,
    dimensions: Query<(), With<DimensionTypeConfig>>,
    mut players: Populated<
        (
            Entity,
            &Owner,
            Ref<Transform>,
            &InDimension,
            Option<&mut Replicated>,
            Option<&GameProfile>,
            Option<&Attributes>,
            (
                &mcrs_minecraft_pose::Pose,
                &ShiftKey,
                &PlayerSprinting,
                Option<&Health>,
                Option<&Air>,
                Option<&Dying>,
                Option<&ClientInfo>,
            ),
            Option<&HiddenBy>,
        ),
        With<Player>,
    >,
    mut commands: Commands,
) {
    for (
        player,
        &Owner(session),
        transform,
        dimension,
        replicated,
        profile,
        attributes,
        (&body_pose, &shift, &sprinting, health, air, dying, info),
        hidden_by,
    ) in &mut players
    {
        if !dimensions.contains(dimension.0) {
            continue;
        }
        let tile = TileKey::at(transform.translation);
        let corpse_removed = dying.is_some_and(|dying| dying.state().corpse_removed());
        let hidden = hidden_by.is_some_and(HiddenBy::hides_body);
        let visibility = visibility(hidden || corpse_removed);
        let sight = sight(hidden_by);
        let Some(mut replicated) = replicated else {
            let id = player_entity_id(session);
            events.push(
                tile,
                id,
                EntityEvent::Spawn(
                    PlayerData::Spawn(PlayerSpawn {
                        viewer: ViewerId(session.0),
                        uuid: profile.map_or(Uuid::nil(), |profile| profile.id),
                        pose: pose(&transform),
                        spawn_profile: spawn_profile(sight.listing(), profile),
                        attributes: attributes.map(stored_attributes).unwrap_or_default(),
                        entries: pose_entries(
                            body_pose, shift, sprinting, health, air, dying, info,
                        ),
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
            continue;
        };
        let id = replicated.id;
        if transform.is_changed() {
            let from = replicated.tile;
            if from != tile {
                events.push(from, id, EntityEvent::Leave { to: tile });
                events.push(tile, id, EntityEvent::Enter { from });
                replicated.tile = tile;
            }
            events.push(
                tile,
                id,
                EntityEvent::Move(PlayerData::Pose(pose(&transform)).into()),
            );
        }
        if replicated.visibility != visibility {
            if corpse_removed {
                events.push(
                    tile,
                    id,
                    EntityEvent::Data(PlayerData::Signal(MobSignal::Removed).into()),
                );
            }
            publish_visibility(&mut events, tile, id, visibility);
            replicated.visibility = visibility;
        }
    }
}

fn visibility(hidden: bool) -> Visibility {
    if hidden {
        Visibility::Hidden
    } else {
        Visibility::Shown
    }
}

fn publish_visibility(
    events: &mut TileEvents,
    tile: TileKey,
    id: EntityId,
    visibility: Visibility,
) {
    let event = match visibility {
        Visibility::Shown => EntityEvent::Show,
        Visibility::Hidden => EntityEvent::Hide,
    };
    events.push(tile, id, event);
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

pub fn publish_player_despawn(
    remove: On<Remove<Replicated>>,
    players: Query<&Replicated>,
    mut events: ResMut<TileEvents>,
) {
    if let Ok(replicated) = players.get(remove.event().entity) {
        events.push(replicated.tile, replicated.id, EntityEvent::Despawn);
    }
}
