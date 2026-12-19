use alloc::vec::Vec;
use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut, Tick};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, MessageWriter, Messages};
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::system::{Local, Query, Res, ResMut};
use bevy_ecs::world::Mut;
use mcrs_minecraft_engine_bus::{GameTime, OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_session::Owner;

use crate::player_sprinting::PlayerSprinting;
use crate::teleport::{Arrival, TeleportSync};

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlayerMotionSet {
    OrderRequests,
    Movement,
    PacketRequests,
    Requests,
    Teleport,
}

#[derive(Message, Clone, Debug, PartialEq)]
pub struct PlayerRequest {
    pub player: Entity,
    pub write: PlayerWrite,
}

impl PlayerRequest {
    #[must_use]
    pub const fn place(player: Entity, arrival: Arrival) -> Self {
        Self {
            player,
            write: PlayerWrite::Place(arrival),
        }
    }

    #[must_use]
    pub const fn stop_sprint(player: Entity, read_at: Tick) -> Self {
        Self {
            player,
            write: PlayerWrite::StopSprint { read_at },
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum PlayerWrite {
    Place(Arrival),
    StopSprint { read_at: Tick },
}

type Targets<'w, 's> = Query<
    'w,
    's,
    (
        &'static Owner,
        Option<(Mut<'static, Transform>, Mut<'static, TeleportSync>)>,
        Option<Mut<'static, PlayerSprinting>>,
    ),
>;

pub(crate) fn has_player_requests(messages: Option<Res<Messages<PlayerRequest>>>) -> bool {
    messages.is_some_and(|messages| !messages.is_empty())
}

pub(crate) fn apply_player_requests(
    mut messages: ResMut<Messages<PlayerRequest>>,
    mut run: Local<Vec<PlayerRequest>>,
    mut targets: Targets,
    time: Res<GameTime>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    run.clear();
    run.extend(messages.drain());
    run.sort_by_key(|request| request.player);
    for group in run.chunk_by(|left, right| left.player == right.player) {
        let Some(target) = group.first().map(|request| request.player) else {
            continue;
        };
        let Ok((&Owner(session), placed, mut sprinting)) = targets.get_mut(target) else {
            continue;
        };
        let placement = group.iter().rev().find_map(|request| match &request.write {
            PlayerWrite::Place(arrival) => Some(arrival),
            PlayerWrite::StopSprint { .. } => None,
        });
        if let Some(arrival) = placement
            && let Some((mut transform, mut sync)) = placed
        {
            transform.set_if_neq(arrival.transform);
            let teleport_id = sync.sent(arrival.transform, *time);
            packets.write(to(
                session,
                PacketPayload::PlayerPosition(arrival.position_packet(teleport_id)),
            ));
            if let Some(look_at) = arrival.look_at.clone() {
                packets.write(to(session, PacketPayload::PlayerLookAt(look_at)));
            }
        }
        for request in group {
            if let PlayerWrite::StopSprint { read_at } = request.write
                && let Some(sprinting) = sprinting.as_mut()
                && sprinting.last_changed() == read_at
            {
                sprinting.set_if_neq(PlayerSprinting(false));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use bevy_ecs::message::MessageRegistry;
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;
    use bevy_math::DVec3;
    use mcrs_minecraft_engine_session::PlayerSession;

    #[test]
    fn the_last_placement_of_a_player_in_one_run_wins_with_one_packet() {
        let mut world = World::new();
        MessageRegistry::register_message::<OutboundPlayerPacket>(&mut world);
        MessageRegistry::register_message::<PlayerRequest>(&mut world);
        world.init_resource::<GameTime>();
        let player = world
            .spawn((
                Owner(PlayerSession(1)),
                Transform::default(),
                TeleportSync::default(),
            ))
            .id();
        let searched = Transform::default().with_translation(DVec3::new(0.5, 64.0, 0.5));
        let respawned = Transform::default().with_translation(DVec3::new(8.5, 70.0, 8.5));
        world.write_message(PlayerRequest::place(player, Arrival::absolute(searched)));
        world.write_message(PlayerRequest::place(player, Arrival::absolute(respawned)));

        world.run_system_once(apply_player_requests).unwrap();

        let told: Vec<_> = world
            .resource_mut::<Messages<OutboundPlayerPacket>>()
            .drain()
            .filter_map(|packet| match packet.data {
                PacketPayload::PlayerPosition(position) => {
                    Some((position.teleport_id.0, position.position))
                }
                _ => None,
            })
            .collect();
        let pending = world
            .get::<TeleportSync>(player)
            .and_then(TeleportSync::pending)
            .map(|pending| (pending.id, pending.destination));
        assert_eq!(
            (world.get::<Transform>(player).copied(), told, pending),
            (
                Some(respawned),
                vec![(1, respawned.translation)],
                Some((1, respawned))
            )
        );
    }
}
