use bevy_app::{App, Plugin};
use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_bus::PacketTarget;
use mcrs_minecraft_engine_connection::server_side_connection_event::Leave;
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_text::Text;

use crate::presence_line::{presence_text, send_line};

#[derive(Event, Clone, Debug)]
pub struct LeaveAnnouncement {
    pub profile: GameProfile,
    pub message: Option<Text>,
    pub audience: PacketTarget,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct LeaveAnnouncerPlugin;

impl Plugin for LeaveAnnouncerPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(announce_leave);
    }
}

fn announce_leave(leave: On<Leave>, mut commands: Commands) {
    let mut announcement = LeaveAnnouncement {
        profile: leave.profile.clone(),
        message: Some(presence_text(&leave.profile, "multiplayer.player.left")),
        audience: PacketTarget::AllPlayers,
    };
    commands.queue(move |world: &mut World| {
        world.trigger_ref(&mut announcement);
        send_line(world, announcement.message, announcement.audience);
    });
}
