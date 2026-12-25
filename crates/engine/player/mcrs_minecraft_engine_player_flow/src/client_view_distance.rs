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
                .filter(|(_, dimension, _, _)| dimension.0 == entity)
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
    let of_dimension = dimension.map(|&limit| {
        if limit == MaxViewDistance::HELD {
            MaxViewDistance::MIN
        } else {
            limit
        }
    });
    let limit = player.copied().or(of_dimension).unwrap_or_default();
    PlayerViewDistance::new(requested, limit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_core::MainArm;
    use mcrs_minecraft_protocol::client_information::{ChatMode, DisplayedSkinParts};

    #[test]
    fn menu_dev_008_the_limit_of_the_player_replaces_the_limit_of_the_dimension() {
        let limit = |columns| Some(MaxViewDistance::new(columns).unwrap());
        let held = Some(MaxViewDistance::HELD);
        let cases = [
            (96, limit(24), limit(8), 24),
            (96, limit(4), limit(8), 4),
            (96, None, limit(8), 8),
            (96, None, limit(96), 96),
            (96, None, None, 16),
            (12, None, None, 12),
            (0, limit(24), None, 2),
            (1, None, limit(2), 2),
            (0, held, None, 1),
            (1, held, None, 1),
            (96, held, limit(8), 1),
            (0, None, held, 2),
            (96, None, held, 2),
        ];
        for (requested, player, dimension, expected) in cases {
            let info = ClientInfo {
                locale: String::new(),
                view_distance: requested,
                chat_mode: ChatMode::default(),
                displayed_skin_parts: DisplayedSkinParts::new(),
                main_arm: MainArm::default(),
            };
            assert_eq!(
                view_distance(Some(&info), player.as_ref(), dimension.as_ref()).distance(),
                expected,
                "request {requested}, player {player:?}, dimension {dimension:?}"
            );
        }
    }
}
