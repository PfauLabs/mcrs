use bevy_ecs::entity::Entity;
use bevy_ecs::system::Commands;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_connection::server_side_connection_event::{Auth, Login};
use mcrs_minecraft_engine_shared::GameProfile;

use crate::admission::admit_login;
use crate::join_sources::enter_world;

pub(crate) fn request_auth(mut commands: Commands, connection: Entity, profile: GameProfile) {
    commands.entity(connection).try_insert(profile);
    commands.queue(move |world: &mut World| {
        let mut auth = Auth {
            entity: connection,
            refusal: None,
        };
        world.trigger_ref(&mut auth);
        world.flush();
        if let Err(error) = world.run_system_cached_with(admit_login, auth) {
            tracing::error!(%error, "a login was not decided");
        }
    });
}

pub(crate) fn request_entry(mut commands: Commands, connection: Entity) {
    commands.queue(move |world: &mut World| {
        let mut login = Login {
            entity: connection,
            refusal: None,
        };
        world.trigger_ref(&mut login);
        world.flush();
        if let Err(error) = world.run_system_cached_with(enter_world, login) {
            tracing::error!(%error, "an entry to the world was not decided");
        }
    });
}
