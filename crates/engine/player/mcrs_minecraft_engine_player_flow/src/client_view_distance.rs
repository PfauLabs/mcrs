use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::RemovedComponents;
use bevy_ecs::prelude::{Changed, Or, Query, With};
use bevy_ecs::query::QueryItem;
use mcrs_minecraft_core::MaxViewDistance;
use mcrs_minecraft_engine_dimension::{Dimension, InDimension};
use mcrs_minecraft_engine_player_state::ClientInfo;
use mcrs_minecraft_engine_session::PlayerViewDistance;

pub(crate) type ViewDistanceInputChanged = Or<(Changed<ClientInfo>, Changed<MaxViewDistance>)>;

type ViewingPlayer = (
    &'static ClientInfo,
    &'static InDimension,
    Option<&'static MaxViewDistance>,
    &'static mut PlayerViewDistance,
);

pub(crate) fn derive_view_distances(
    changed: Query<Entity, ViewDistanceInputChanged>,
    mut unlimited: RemovedComponents<MaxViewDistance>,
    dimensions: Query<Option<&MaxViewDistance>, With<Dimension>>,
    mut players: Query<ViewingPlayer>,
) {
    let derive = |(info, dimension, own, mut view): QueryItem<'_, '_, ViewingPlayer>| {
        let limit = dimensions.get(dimension.0).ok().flatten();
        view.set_if_neq(view_distance(Some(info), own, limit));
    };
    for entity in changed.iter().chain(unlimited.read()) {
        if dimensions.contains(entity) {
            players
                .iter_mut()
                .filter(|(_, dimension, own, _)| dimension.0 == entity && own.is_none())
                .for_each(derive);
        } else if let Ok(player) = players.get_mut(entity) {
            derive(player);
        }
    }
}

pub(crate) fn view_distance(
    info: Option<&ClientInfo>,
    player: Option<&MaxViewDistance>,
    dimension: Option<&MaxViewDistance>,
) -> PlayerViewDistance {
    let requested = info.map_or(MaxViewDistance::MIN.columns(), |info| info.view_distance);
    let limit = MaxViewDistance::in_force(player.copied(), dimension.copied());
    PlayerViewDistance::new(requested, limit)
}
