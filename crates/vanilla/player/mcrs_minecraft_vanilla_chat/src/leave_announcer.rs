use bevy_app::{App, Plugin};
use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_bus::PacketTarget;
use mcrs_minecraft_engine_bus::server_side_connection_event::Leave;
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_text::Text;

use crate::presence_line::{presence_text, send_line};

#[derive(EntityEvent, Clone, Debug)]
pub struct LeaveAnnouncement {
    pub entity: Entity,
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

fn announce_leave(leave: On<Leave>, profiles: Query<&GameProfile>, mut commands: Commands) {
    let Ok(profile) = profiles.get(leave.entity) else {
        return;
    };
    let mut announcement = LeaveAnnouncement {
        entity: leave.entity,
        message: Some(presence_text(profile, "multiplayer.player.left")),
        audience: PacketTarget::AllPlayers,
    };
    commands.queue(move |world: &mut World| {
        world.trigger_ref(&mut announcement);
        send_line(world, announcement.message, announcement.audience);
    });
}
