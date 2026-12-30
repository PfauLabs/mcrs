use bevy_ecs::prelude::*;
use glam::DVec3;
use mcrs_minecraft_client_player::LocalMotion;
use mcrs_minecraft_client_session::{JoinedGame, LocalPlayer};
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_entity::{Passengers, Riding};
use mcrs_minecraft_engine_entity_motion::Contacts;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_visual::{
    ClientEntity, EntityFormQuery, KindTicks, Living, Seat, SeatSlot, SeatVehicle,
};
use mcrs_minecraft_motion_state::{Transform, Velocity};
use mcrs_minecraft_player_motion_state::Teleport;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundSetPassengers, ClientboundTeleportEntity,
};

use crate::network_entities::NetworkEntities;
use crate::remembered_vehicle::RememberedVehicle;
use crate::velocity_approach::VelocityApproach;

pub(crate) fn on_set_passengers(
    event: On<Received<ClientboundSetPassengers>>,
    entities: Res<NetworkEntities>,
    connections: Query<&JoinedGame>,
    own_player: Query<Entity, With<LocalPlayer>>,
    kinds: Query<&EntityType>,
    vehicles: Query<&Passengers>,
    riding: Query<&Riding>,
    poses: Query<&Pose>,
    mut remembered: ResMut<RememberedVehicle>,
    mut commands: Commands,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let own_id = connections
        .get(event.entity)
        .ok()
        .map(|joined| joined.player_id);
    let resolve = |network_id: i32| {
        if own_id == Some(network_id) {
            own_player.single().ok()
        } else {
            entities.get(network_id)
        }
    };
    let Some(vehicle) = resolve(packet.vehicle.0) else {
        return;
    };
    if let Ok(passengers) = vehicles.get(vehicle) {
        for passenger in passengers.iter() {
            commands.entity(passenger).try_remove::<Riding>();
        }
    }
    let carries_none = kinds
        .get(vehicle)
        .is_ok_and(|kind| matches!(kind, EntityType::Marker | EntityType::OminousItemSpawner));
    if carries_none {
        return;
    }
    for (index, id) in packet.passengers.iter().enumerate() {
        let Some(passenger) = resolve(id.0) else {
            continue;
        };
        let repeated = packet
            .passengers
            .iter()
            .take(index)
            .any(|earlier| resolve(earlier.0) == Some(passenger));
        if repeated || carries(vehicle, passenger, &riding) {
            continue;
        }
        commands.entity(passenger).insert(Riding(vehicle));
        if poses
            .get(passenger)
            .is_ok_and(|pose| *pose != Pose::Standing)
        {
            commands.entity(passenger).insert(Pose::Standing);
        }
        if own_id == Some(id.0) {
            remembered.forget();
        }
    }
}

fn carries(vehicle: Entity, passenger: Entity, riding: &Query<&Riding>) -> bool {
    let mut current = vehicle;
    loop {
        if current == passenger {
            return true;
        }
        match riding.get(current) {
            Ok(Riding(below)) => current = *below,
            Err(_) => return false,
        }
    }
}

pub(crate) fn remember_carried_player(
    removed: Entity,
    network_id: i32,
    riding: &Query<&Riding>,
    own_player: &Query<Entity, With<LocalPlayer>>,
    remembered: &mut RememberedVehicle,
) {
    if let Ok(player) = own_player.single()
        && player != removed
        && carries(player, removed, riding)
    {
        remembered.remember(network_id);
    }
}

pub(crate) fn teleport_of(packet: &ClientboundTeleportEntity) -> Teleport {
    Teleport {
        position: packet.position,
        velocity: packet.velocity,
        look: packet.look,
        relative: packet.relatives,
    }
}

pub(crate) fn stop_passengers(
    mut passengers: Query<
        (&mut Velocity, Option<&mut VelocityApproach>),
        (With<Riding>, With<ClientEntity>, Without<Contacts>),
    >,
) {
    for (mut velocity, approach) in &mut passengers {
        velocity.set_if_neq(Velocity::default());
        if let Some(mut approach) = approach {
            approach.set_if_neq(VelocityApproach::default());
        }
    }
}

pub(crate) fn stop_local_passenger(
    player: Single<(&mut LocalMotion, &mut Velocity), (With<LocalPlayer>, With<Riding>)>,
) {
    let (mut motion, mut velocity) = player.into_inner();
    if motion.0.body.velocity != DVec3::ZERO {
        motion.0.body.velocity = DVec3::ZERO;
    }
    if velocity.0 != DVec3::ZERO {
        velocity.0 = DVec3::ZERO;
    }
}

pub(crate) fn seat_local_player(
    player: Single<
        (
            Entity,
            &Riding,
            EntityFormQuery,
            &mut LocalMotion,
            &mut Transform,
        ),
        With<LocalPlayer>,
    >,
    vehicles: Query<
        (
            &EntityType,
            EntityFormQuery,
            &KindTicks,
            Option<&Living>,
            &Transform,
            &Passengers,
        ),
        Without<LocalPlayer>,
    >,
    game_time: Option<Res<GameTime>>,
) {
    let (id, riding, form, mut motion, mut transform) = player.into_inner();
    let Ok((&vehicle_kind, vehicle_form, ticks, living, vehicle_transform, passengers)) =
        vehicles.get(riding.0)
    else {
        return;
    };
    let Some(index) = passengers.iter().position(|passenger| passenger == id) else {
        return;
    };
    let seat = Seat::of(
        SeatVehicle {
            kind: vehicle_kind,
            form: vehicle_form.into(),
            ticks: *ticks,
            walk: living.map(|living| &living.walk),
        },
        vehicle_transform,
        game_time.map_or(0, |time| time.0),
    );
    let slot = SeatSlot {
        index,
        count: passengers.len(),
    };
    let rider = SeatVehicle {
        kind: EntityType::Player,
        form: form.into(),
        ticks: KindTicks::default(),
        walk: None,
    };
    let seat = seat.position(rider, slot);
    if motion.0.body.position != seat {
        motion.0.body.position = seat;
    }
    if transform.translation != seat {
        transform.translation = seat;
    }
}
