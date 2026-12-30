use bevy_ecs::lifecycle::{Remove, RemovedComponents};
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Changed, DetectChanges, Entity, Or, Query, Ref, ResMut, With};
use bevy_ecs::schedule::SystemSet;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_dimension::{DimensionTypeConfig, InDimension};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_health::Dying;
use mcrs_minecraft_engine_shared::{HiddenBy, TileEvents};
use mcrs_minecraft_entity_key::{EntityId, TileKey};
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_replication::{MobSignal, PlayerData, Pose};

use crate::replicated::{Replicated, Visibility};

const HIDDEN_STEP: f64 = 0.5;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct PublishPlayerTiles;

pub(crate) fn pose(transform: &Transform) -> Pose {
    Pose {
        position: transform.translation,
        look: transform.rotation.into(),
    }
}

type Restated = Or<(
    Changed<Transform>,
    Changed<HiddenBy>,
    Changed<Dying>,
    Changed<InDimension>,
)>;

type PlayerTileRow = (
    Ref<'static, Transform>,
    &'static InDimension,
    &'static mut Replicated,
    Option<&'static Dying>,
    Option<&'static HiddenBy>,
);

#[cfg_attr(
    feature = "telemetry-tracy",
    tracing::instrument(name = "aoi::publish_player_tiles", skip_all)
)]
pub(crate) fn publish_player_tiles(
    mut events: ResMut<TileEvents>,
    dimensions: Query<(), With<DimensionTypeConfig>>,
    changed: Query<Entity, (With<Player>, With<Replicated>, Restated)>,
    mut revived: RemovedComponents<Dying>,
    mut revealed: RemovedComponents<HiddenBy>,
    mut players: Query<PlayerTileRow, With<Player>>,
) {
    for player in &changed {
        let Ok((transform, dimension, mut replicated, dying, hidden_by)) = players.get_mut(player)
        else {
            continue;
        };
        if !dimensions.contains(dimension.0) {
            continue;
        }
        let visibility = visibility(hidden_by, dying);
        if transform.is_changed() && !replicated.is_added() {
            publish_step(&mut events, &mut replicated, &transform, visibility);
        }
        follow_visibility(&mut events, &mut replicated, &transform, visibility, dying);
    }
    for player in revived.read().chain(revealed.read()) {
        let Ok((transform, dimension, mut replicated, dying, hidden_by)) = players.get_mut(player)
        else {
            continue;
        };
        if !dimensions.contains(dimension.0) {
            continue;
        }
        let visibility = visibility(hidden_by, dying);
        follow_visibility(&mut events, &mut replicated, &transform, visibility, dying);
    }
}

fn publish_step(
    events: &mut TileEvents,
    replicated: &mut Replicated,
    transform: &Transform,
    visibility: Visibility,
) {
    let position = transform.translation;
    let worth_sending = match (replicated.visibility, visibility) {
        (Visibility::Shown, _) => true,
        (Visibility::Hidden, Visibility::Shown) => false,
        (Visibility::Hidden, Visibility::Hidden) => {
            TileKey::at(position) != replicated.tile
                || position.distance_squared(replicated.position) >= HIDDEN_STEP * HIDDEN_STEP
        }
    };
    if worth_sending {
        publish_move(events, replicated, transform);
    }
}

fn publish_move(events: &mut TileEvents, replicated: &mut Replicated, transform: &Transform) {
    let tile = TileKey::at(transform.translation);
    let from = replicated.tile;
    let id = replicated.id;
    if from != tile {
        events.push(from, id, EntityEvent::Leave { to: tile });
        events.push(tile, id, EntityEvent::Enter { from });
        replicated.tile = tile;
    }
    events.push(
        tile,
        id,
        EntityEvent::Move(PlayerData::Pose(pose(transform)).into()),
    );
    replicated.position = transform.translation;
}

fn follow_visibility(
    events: &mut TileEvents,
    replicated: &mut Replicated,
    transform: &Transform,
    visibility: Visibility,
    dying: Option<&Dying>,
) {
    if replicated.visibility == visibility {
        return;
    }
    if visibility == Visibility::Shown {
        publish_move(events, replicated, transform);
    }
    let (tile, id) = (replicated.tile, replicated.id);
    if corpse_removed(dying) {
        events.push(
            tile,
            id,
            EntityEvent::Data(PlayerData::Signal(MobSignal::Removed).into()),
        );
    }
    publish_visibility(events, tile, id, visibility);
    replicated.visibility = visibility;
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
