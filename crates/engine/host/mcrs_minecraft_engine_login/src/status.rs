use std::collections::BTreeMap;

use bevy_app::{App, Plugin, Update};
use bevy_ecs::change_detection::{Res, ResMut};
use bevy_ecs::entity::{Entity, EntityHashMap};
use bevy_ecs::lifecycle::Remove;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Resource, resource_changed};
use bevy_ecs::query::With;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::Query;
use mcrs_minecraft_engine_connection::server_side_connection_event::Join;
use mcrs_minecraft_engine_connection::{ServerSideConnection, StatusPublisher};
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_network_server::StatusPlayers;
use mcrs_minecraft_protocol::uuid::Uuid;

pub struct StatusPlugin;

impl Plugin for StatusPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(on_join_handle);
        app.add_observer(on_disconnect_handle);
        app.add_systems(
            Update,
            publish_status_players
                .run_if(resource_changed::<OnlinePlayers>)
                .before(mcrs_minecraft_engine_connection::NetworkSet::RefreshStatus),
        );
        app.init_resource::<OnlinePlayers>();
    }
}

fn publish_status_players(players: Res<OnlinePlayers>, mut publisher: ResMut<StatusPublisher>) {
    publisher.publish(players.list());
}

#[derive(Resource, Default)]
struct OnlinePlayers {
    in_join_order: BTreeMap<u64, (Uuid, String)>,
    join_numbers: EntityHashMap<u64>,
    next_join_number: u64,
}

impl OnlinePlayers {
    fn join(&mut self, entity: Entity, profile: &GameProfile) {
        let number = self.next_join_number;
        self.next_join_number = number.wrapping_add(1);
        self.join_numbers.insert(entity, number);
        self.in_join_order
            .insert(number, (profile.id, profile.username.clone()));
    }

    fn leave(&mut self, entity: Entity) {
        if let Some(number) = self.join_numbers.remove(&entity) {
            self.in_join_order.remove(&number);
        }
    }

    fn list(&self) -> StatusPlayers {
        StatusPlayers {
            players: self.in_join_order.values().cloned().collect(),
        }
    }
}

fn on_disconnect_handle(
    trigger: On<Remove<ServerSideConnection>>,
    mut players: ResMut<OnlinePlayers>,
) {
    players.leave(trigger.event().entity);
}

fn on_join_handle(
    join: On<Join>,
    connections: Query<&GameProfile, With<ServerSideConnection>>,
    mut players: ResMut<OnlinePlayers>,
) {
    if !players.join_numbers.contains_key(&join.entity)
        && let Ok(profile) = connections.get(join.entity)
    {
        players.join(join.entity, profile);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_connection_fixtures::PlayedConnection;
    use mcrs_minecraft_network::Inbound;
    use mcrs_minecraft_profile::ProfileProperties;
    use mcrs_minecraft_protocol::EndpointProfile;

    fn profile(number: u128) -> GameProfile {
        GameProfile {
            id: Uuid::from_u128(number),
            username: format!("player{number}"),
            properties: ProfileProperties::default(),
        }
    }

    fn connect(app: &mut App, number: u128) -> Entity {
        let raw = PlayedConnection::new(Inbound::FromClient, EndpointProfile::NATIVE)
            .unwrap()
            .raw;
        let entity = app
            .world_mut()
            .spawn((ServerSideConnection { raw: Box::new(raw) }, profile(number)))
            .id();
        app.world_mut().trigger(Join { entity });
        entity
    }

    fn listed(app: &App) -> Vec<(Uuid, String)> {
        app.world().resource::<OnlinePlayers>().list().players
    }

    fn entries(numbers: &[u128]) -> Vec<(Uuid, String)> {
        numbers
            .iter()
            .map(|&number| (Uuid::from_u128(number), format!("player{number}")))
            .collect()
    }

    #[test]
    fn a_mass_leave_with_joins_keeps_the_others_in_join_order() {
        let mut app = App::new();
        app.init_resource::<OnlinePlayers>()
            .add_observer(on_join_handle)
            .add_observer(on_disconnect_handle);
        let joined: Vec<Entity> = (0..8)
            .map(|number| {
                let entity = connect(&mut app, number);
                app.update();
                entity
            })
            .collect();
        assert_eq!(listed(&app), entries(&[0, 1, 2, 3, 4, 5, 6, 7]));

        for (number, entity) in joined.into_iter().enumerate() {
            if number % 3 != 1 {
                app.world_mut().despawn(entity);
            }
        }
        connect(&mut app, 8);
        app.update();

        assert_eq!(listed(&app), entries(&[1, 4, 7, 8]));
    }
}
