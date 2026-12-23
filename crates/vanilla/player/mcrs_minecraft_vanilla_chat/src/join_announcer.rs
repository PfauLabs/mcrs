use bevy_app::{App, Plugin};
use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_bus::PacketTarget;
use mcrs_minecraft_engine_connection::server_side_connection_event::Join;
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_text::Text;

use crate::presence_line::{presence_text, send_line};

#[derive(EntityEvent, Clone, Debug)]
pub struct JoinAnnouncement {
    pub entity: Entity,
    pub message: Option<Text>,
    pub audience: PacketTarget,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct JoinAnnouncerPlugin;

impl Plugin for JoinAnnouncerPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(announce_join);
    }
}

fn announce_join(join: On<Join>, profiles: Query<&GameProfile>, mut commands: Commands) {
    let Ok(profile) = profiles.get(join.entity) else {
        return;
    };
    let mut announcement = JoinAnnouncement {
        entity: join.entity,
        message: Some(presence_text(profile, "multiplayer.player.joined")),
        audience: PacketTarget::AllPlayers,
    };
    commands.queue(move |world: &mut World| {
        world.trigger_ref(&mut announcement);
        send_line(world, announcement.message, announcement.audience);
    });
}
