use bevy::prelude::*;
use mcrs_minecraft_client_connection::ClientNetworkSystems;

use crate::frame_target::{FrameTarget, FrameTargetSystems, aim_frame};
use crate::player_killed::{self, PlayerKilled};
use crate::request_respawn::{self, RequestRespawn};
use crate::send_chat::{SendChat, send_chat};
use mcrs_minecraft_client_session::Player;

pub struct ClientWorldPlugin;

impl Plugin for ClientWorldPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<Player, FrameTarget>()
            .add_message::<PlayerKilled>()
            .add_message::<RequestRespawn>()
            .add_message::<SendChat>()
            .add_observer(player_killed::on_player_combat_kill)
            .add_systems(PostUpdate, aim_frame.in_set(FrameTargetSystems))
            .add_systems(
                Update,
                request_respawn::send_respawn_requests
                    .run_if(on_message::<RequestRespawn>)
                    .after(ClientNetworkSystems::Receive)
                    .before(ClientNetworkSystems::Flush),
            )
            .add_systems(
                Update,
                send_chat
                    .run_if(on_message::<SendChat>)
                    .after(ClientNetworkSystems::Receive)
                    .before(ClientNetworkSystems::Flush),
            );
    }
}
