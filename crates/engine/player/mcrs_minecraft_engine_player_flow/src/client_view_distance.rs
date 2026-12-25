use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::prelude::{Changed, Query};
use mcrs_minecraft_engine_player_state::ClientInfo;
use mcrs_minecraft_engine_session::PlayerViewDistance;

pub(crate) fn follow_client_view_distance(
    mut players: Query<(&ClientInfo, &mut PlayerViewDistance), Changed<ClientInfo>>,
) {
    for (info, view) in &mut players {
        view.map_unchanged(|view| &mut view.distance)
            .set_if_neq(clamp_view_distance(info.view_distance));
    }
}

const MAX_VIEW_DISTANCE: u8 = 96;

pub(crate) fn clamp_view_distance(asked: u8) -> u8 {
    asked.clamp(2, MAX_VIEW_DISTANCE)
}
