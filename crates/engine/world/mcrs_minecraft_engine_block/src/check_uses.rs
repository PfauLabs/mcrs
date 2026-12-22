use crate::block_break::{eye_position, in_reach, reach};
use crate::use_item_on_request::{UseItemOnCheck, UseItemOnRequest, UseItemOnState, UseRefusal};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Query};
use bevy_ecs::world::World;
use bevy_math::Vec3;
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_player_state::{PlayerBody, TeleportSync, UnloadedClient};
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundUseItemOn;
use mcrs_minecraft_volume::Volume;

const LOWEST_CURSOR: f32 = -0.5;
const HIGHEST_CURSOR: f32 = 1.5;

type UserItem<'a> = (
    PlayerBody,
    &'a InDimension,
    &'a Transform,
    Option<&'a TeleportSync>,
);

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct MainHandClaimed(bool);

pub(crate) fn handle_use_item_on(
    on: On<Received<ServerboundUseItemOn>>,
    unloaded: Query<(), With<UnloadedClient>>,
    users: Query<UserItem>,
    world: WorldView,
    mut commands: Commands,
) {
    let Some(p) = on.packet() else {
        return;
    };
    if unloaded.contains(on.entity) {
        return;
    }
    let mut request = UseItemOnRequest {
        entity: on.entity,
        hand: p.hand,
        block_pos: p.block_pos,
        face: p.face,
        cursor: Vec3::new(p.cursor_x, p.cursor_y, p.cursor_z),
        sequence: p.sequence,
        state: UseItemOnState::Open,
    };
    if let Some(refusal) = refusal(&request, &users, &world) {
        request.state = UseItemOnState::Refused(refusal);
    }
    commands.queue(move |world: &mut World| settle_use(world, request));
}

fn settle_use(world: &mut World, mut request: UseItemOnRequest) {
    let covered = request.hand == Hand::Off
        && world
            .get::<MainHandClaimed>(request.entity)
            .is_some_and(|main_hand| main_hand.0);
    if request.state == UseItemOnState::Open {
        let mut check = UseItemOnCheck::new(request);
        if covered {
            let _ = check.claim();
        } else {
            world.trigger_ref(&mut check);
            world.flush();
        }
        request = *check.request();
    }
    if request.hand == Hand::Main
        && let Some(mut main_hand) = world.get_mut::<MainHandClaimed>(request.entity)
    {
        main_hand.set_if_neq(MainHandClaimed(request.state == UseItemOnState::Claimed));
    }
    world.write_message(request);
    world.trigger(request);
}

fn refusal(
    request: &UseItemOnRequest,
    users: &Query<UserItem>,
    world: &WorldView,
) -> Option<UseRefusal> {
    let Ok((body, dimension, transform, teleport)) = users.get(request.entity) else {
        return Some(UseRefusal::Invalid);
    };
    let eye = eye_position(transform.translation, body.dimensions());
    let reached = reach(body.attributes.map(Attributes::instances))
        .is_some_and(|limit| in_reach(eye, request.block_pos, limit));
    let on_block = request
        .cursor
        .to_array()
        .iter()
        .all(|value| (LOWEST_CURSOR..=HIGHEST_CURSOR).contains(value));
    if request.sequence.0 < 0 || !reached || !on_block {
        return Some(UseRefusal::Invalid);
    }
    let Some(view) = world.get(dimension.0) else {
        return Some(UseRefusal::Invalid);
    };
    let bounds = view.bounds();
    if !(bounds.min.y..=bounds.max.y).contains(&request.block_pos.y) {
        return Some(UseRefusal::Height);
    }
    teleport
        .is_some_and(|teleport| teleport.pending().is_some())
        .then_some(UseRefusal::Teleport)
}
