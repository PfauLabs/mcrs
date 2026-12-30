use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{DetectChanges, Populated, Query, Ref, ResMut, With};
use bevy_ecs::schedule::SystemSet;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_core::Look;
use mcrs_minecraft_engine_dimension::{DimensionTypeConfig, InDimension};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_health::Dying;
use mcrs_minecraft_engine_shared::{HiddenBy, TileEvents};
use mcrs_minecraft_entity_key::{EntityId, TileKey};
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_replication::{MobSignal, PlayerData, Pose};

use crate::replicated::{Replicated, Visibility};

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct PublishPlayerTiles;

pub(crate) fn pose(transform: &Transform) -> Pose {
    Pose {
        position: transform.translation,
        look: Look {
            yaw: transform.rotation.yaw(),
            pitch: transform.rotation.pitch(),
        },
    }
}

#[cfg_attr(
    feature = "telemetry-tracy",
    tracing::instrument(name = "aoi::publish_player_tiles", skip_all)
)]
pub(crate) fn publish_player_tiles(
    mut events: ResMut<TileEvents>,
    dimensions: Query<(), With<DimensionTypeConfig>>,
    mut players: Populated<
        (
            Ref<Transform>,
            &InDimension,
            &mut Replicated,
            Option<&Dying>,
            Option<&HiddenBy>,
        ),
        With<Player>,
    >,
) {
    for (transform, dimension, mut replicated, dying, hidden_by) in &mut players {
        if replicated.is_added() || !dimensions.contains(dimension.0) {
            continue;
        }
        let tile = TileKey::at(transform.translation);
        let corpse_removed = corpse_removed(dying);
        let visibility = visibility(hidden_by, dying);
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

fn corpse_removed(dying: Option<&Dying>) -> bool {
    dying.is_some_and(|dying| dying.state().corpse_removed())
}

pub(crate) fn visibility(hidden_by: Option<&HiddenBy>, dying: Option<&Dying>) -> Visibility {
    if hidden_by.is_some_and(HiddenBy::hides_entity) || corpse_removed(dying) {
        Visibility::Hidden
    } else {
        Visibility::Shown
    }
}

pub(crate) fn publish_visibility(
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

pub fn publish_player_despawn(
    remove: On<Remove<Replicated>>,
    players: Query<&Replicated>,
    mut events: ResMut<TileEvents>,
) {
    if let Ok(replicated) = players.get(remove.event().entity) {
        events.push(replicated.tile, replicated.id, EntityEvent::Despawn);
    }
}
