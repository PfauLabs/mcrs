use bevy_ecs::component::Component;
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{
    Commands, DetectChanges, Entity, Has, Populated, Query, Ref, ResMut, With,
};
use mcrs_engine_tile_delta::{EntityEvent, ViewerId};
use mcrs_minecraft_damage::Air;
use mcrs_minecraft_engine_damage::{Dying, Health};
use mcrs_minecraft_engine_dimension::{DimensionTypeConfig, InDimension};
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_entity_key::{EntityId, TileKey};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_replication::{AttributeState, PlayerData, PlayerSpawn, Pose};

use crate::publish_pose::pose_entries;
use mcrs_minecraft_engine_player_state::{
    ListedGameMode, PlayerSprinting, ShiftKey, player_network_id,
};
use mcrs_minecraft_engine_shared::{GameProfile, Listing, Replicated, TileEvents, Visibility};

#[derive(Component, Clone, Copy, Debug, Default)]
#[component(storage = "SparseSet")]
pub struct HiddenPlayer;

#[derive(Component, Clone, Copy, Debug, Default)]
#[component(storage = "SparseSet")]
pub struct UnlistedPlayer;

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
        reason = "allocates only when a player first enters replication: clones of the profile name, properties and attributes for the spawn data, and the spawn data moves into the tile events"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(5))]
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
            Option<&ListedGameMode>,
            Option<&Attributes>,
            (
                &mcrs_minecraft_pose::Pose,
                &ShiftKey,
                &PlayerSprinting,
                Option<&Health>,
                Option<&Air>,
                Option<&Dying>,
            ),
            Has<HiddenPlayer>,
            Has<UnlistedPlayer>,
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
        game_mode,
        attributes,
        (&body_pose, &shift, &sprinting, health, air, dying),
        hidden,
        unlisted,
    ) in &mut players
    {
        if !dimensions.contains(dimension.0) {
            continue;
        }
        let tile = TileKey::at(transform.translation);
        let game_mode = game_mode.map(|mode| mode.0).unwrap_or_default();
        let visibility = visibility(hidden);
        let listing = listing(unlisted);
        let Some(mut replicated) = replicated else {
            let id = player_entity_id(session);
            events.push(
                tile,
                id,
                EntityEvent::Spawn(
                    PlayerData::Spawn(PlayerSpawn {
                        viewer: ViewerId(session.0),
                        uuid: profile.map_or(Uuid::nil(), |profile| profile.id),
                        username: profile
                            .map(|profile| profile.username.clone())
                            .unwrap_or_default(),
                        properties: profile
                            .map(|profile| profile.properties.clone())
                            .unwrap_or_default(),
                        pose: pose(&transform),
                        game_mode,
                        attributes: attributes.map(stored_attributes).unwrap_or_default(),
                        entries: pose_entries(body_pose, shift, sprinting, health, air, dying),
                    })
                    .into(),
                ),
            );
            if visibility == Visibility::Hidden {
                publish_visibility(&mut events, tile, id, visibility);
            }
            if listing == Listing::Unlisted {
                publish_listing(&mut events, tile, id, listing);
            }
            commands.entity(player).insert(Replicated {
                id,
                tile,
                game_mode,
                visibility,
                listing,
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
        if replicated.game_mode != game_mode {
            replicated.game_mode = game_mode;
            events.push(
                tile,
                id,
                EntityEvent::Data(PlayerData::GameMode(game_mode).into()),
            );
        }
        if replicated.visibility != visibility {
            publish_visibility(&mut events, tile, id, visibility);
            replicated.visibility = visibility;
        }
        if replicated.listing != listing {
            publish_listing(&mut events, tile, id, listing);
            replicated.listing = listing;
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

fn listing(unlisted: bool) -> Listing {
    if unlisted {
        Listing::Unlisted
    } else {
        Listing::Listed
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

fn publish_listing(events: &mut TileEvents, tile: TileKey, id: EntityId, listing: Listing) {
    let data = match listing {
        Listing::Listed => PlayerData::List,
        Listing::Unlisted => PlayerData::Unlist,
    };
    events.push(tile, id, EntityEvent::Data(data.into()));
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
