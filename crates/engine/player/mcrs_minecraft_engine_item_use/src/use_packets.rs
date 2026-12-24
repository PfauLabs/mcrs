use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::query::{QueryData, With, Without};
use bevy_ecs::system::{Commands, Query, Res, SystemParam};
use bevy_ecs::world::World;
use glam::{DVec3, Vec3};
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_entity::{Rotation, Transform};
use mcrs_minecraft_engine_entity_motion_replication::{EntityTarget, EntityTargets};
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_player_state::{PlayerBody, TeleportSync, UnloadedClient};
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundClientTickEnd, ServerboundInteract, ServerboundUseItem, ServerboundUseItemOn,
};
use mcrs_minecraft_volume::Volume;
use mcrs_voxel::BlockPos;

use crate::active_use::ActiveUse;
use crate::click::{Click, Step};
use crate::correction::MispredictedSlots;
use crate::hand_slot::{hand_slot, hand_stack};
use crate::item_cooldowns::ItemCooldowns;
use crate::item_use::{
    ItemUse, UseEntityRequest, UseItemCheck, UseItemClaim, UseItemOnRequest, UseItemRefusal,
    UseItemRequest, UseItemState, UseStep, UsedBlock, UsedEntity,
};

const LOWEST_CURSOR: f32 = -0.5;
const HIGHEST_CURSOR: f32 = 1.5;
const REACH_MARGIN: f64 = 3.0;

#[derive(QueryData)]
pub(crate) struct User {
    transform: &'static Transform,
    body: PlayerBody,
    dimension: Option<&'static InDimension>,
    teleport: Option<&'static TeleportSync>,
    mode: Option<&'static PlayerGameMode>,
    slots: Option<&'static Slots>,
    selected: Option<&'static Selected>,
    cooldowns: &'static ItemCooldowns,
}

impl UserItem<'_, '_> {
    fn stack(&self, hand: Hand) -> Option<Entity> {
        hand_stack(self.slots, self.selected, hand)
    }

    fn reaches(&self, target: &EntityTarget, point: DVec3) -> bool {
        let limit = self.body.range(Attribute::EntityInteractionRange) + REACH_MARGIN;
        let eye = self.body.dimensions().eye(self.transform.translation);
        let nearest = eye.max(target.bounds.min).min(target.bounds.max);
        [nearest, point]
            .iter()
            .all(|&place| eye.distance_squared(place) < limit * limit)
    }

    fn open_teleport(&self) -> Option<UseItemRefusal> {
        self.teleport
            .is_some_and(|teleport| teleport.pending().is_some())
            .then_some(UseItemRefusal::Teleport)
    }
}

#[derive(SystemParam)]
pub(crate) struct Users<'w, 's> {
    users: Query<'w, 's, User, (With<Owner>, Without<UnloadedClient>, Without<Dying>)>,
    stacks: Option<Stacks<'w, 's>>,
    clock: Res<'w, BirthClock>,
}

impl Users<'_, '_> {
    fn refusal(&self, user: &UserItem<'_, '_>, item_use: &ItemUse) -> Option<UseItemRefusal> {
        let needs_item = item_use.step == UseStep::Item || item_use.hand == Hand::Off;
        if needs_item && item_use.stack.is_none() {
            return Some(UseItemRefusal::EmptyHand);
        }
        if matches!(item_use.step, UseStep::Block(_)) {
            return None;
        }
        if user.mode.is_some_and(|mode| mode.0 == GameMode::Spectator) {
            return Some(UseItemRefusal::Spectator);
        }
        item_use
            .stack
            .zip(self.stacks.as_ref())
            .and_then(|(stack, stacks)| stacks.view(stack))
            .is_some_and(|stack| user.cooldowns.is_active(&stack, self.clock.0))
            .then_some(UseItemRefusal::Cooldown)
    }
}

#[derive(Clone, Copy)]
struct Refusals {
    packet: Option<UseItemRefusal>,
    user: Option<UseItemRefusal>,
}

pub(crate) fn on_interact(
    received: On<Received<ServerboundInteract>>,
    users: Users,
    targets: EntityTargets,
    mut commands: Commands,
) {
    let Some(packet) = received.packet() else {
        return;
    };
    let (entity, hand) = (received.entity, packet.hand);
    let Ok(user) = users.users.get(entity) else {
        return;
    };
    let Some(target) = targets.with_id(packet.entity_id.0) else {
        return;
    };
    let used = UsedEntity {
        entity: target.hit.entity,
        point: target.hit.position + packet.location.0,
    };
    let refusal = if !target.alive || target.spectator || used.entity == entity {
        Some(UseItemRefusal::Target)
    } else if user.reaches(&target, used.point) {
        user.open_teleport()
    } else {
        Some(UseItemRefusal::Reach)
    };
    let item_use = ItemUse {
        entity,
        hand,
        stack: user.stack(hand),
        step: UseStep::Entity(used),
        rotation: user.transform.rotation,
        held: false,
    };
    let refusals = Refusals {
        packet: refusal,
        user: users.refusal(&user, &item_use),
    };
    commands.queue(move |world: &mut World| {
        let settled = settle(world, item_use, refusals);
        world.trigger(UseEntityRequest {
            entity,
            hand,
            target: used,
            held: settled.held,
            state: settled.state,
        });
    });
}

pub(crate) fn on_use_item(
    received: On<Received<ServerboundUseItem>>,
    users: Users,
    mut commands: Commands,
) {
    let Some(packet) = received.packet() else {
        return;
    };
    let (entity, hand, sequence) = (received.entity, packet.hand, packet.sequence);
    let Ok(user) = users.users.get(entity) else {
        return;
    };
    let look = packet.look;
    let refusal = if sequence.0 < 0 {
        Some(UseItemRefusal::Sequence)
    } else if look.is_finite() {
        user.open_teleport()
    } else {
        Some(UseItemRefusal::Look)
    };
    let item_use = ItemUse {
        entity,
        hand,
        stack: user.stack(hand),
        step: UseStep::Item,
        rotation: Rotation::new(look.yaw, look.pitch),
        held: false,
    };
    let refusals = Refusals {
        packet: refusal,
        user: users.refusal(&user, &item_use),
    };
    commands.queue(move |world: &mut World| {
        let settled = settle(world, item_use, refusals);
        let request = UseItemRequest {
            entity,
            hand,
            rotation: item_use.rotation,
            held: settled.held,
            sequence,
            state: settled.state,
        };
        world.write_message(request);
        world.trigger(request);
    });
}

pub(crate) fn on_use_item_on(
    received: On<Received<ServerboundUseItemOn>>,
    users: Users,
    world: WorldView,
    mut commands: Commands,
) {
    let Some(packet) = received.packet() else {
        return;
    };
    let (entity, hand, sequence) = (received.entity, packet.hand, packet.sequence);
    let Ok(user) = users.users.get(entity) else {
        return;
    };
    let target = UsedBlock {
        pos: packet.block_pos,
        face: packet.face,
        cursor: Vec3::new(packet.cursor_x, packet.cursor_y, packet.cursor_z),
    };
    let reached = cursor_in_range(target.cursor)
        && user
            .body
            .reaches_block(user.transform.translation, target.pos);
    let refusal = if sequence.0 < 0 {
        Some(UseItemRefusal::Sequence)
    } else if !reached {
        Some(UseItemRefusal::Reach)
    } else if is_outside_heights(&world, user.dimension, target.pos) {
        Some(UseItemRefusal::Height)
    } else {
        user.open_teleport()
    };
    let item_use = ItemUse {
        entity,
        hand,
        stack: user.stack(hand),
        step: UseStep::Block(target),
        rotation: user.transform.rotation,
        held: false,
    };
    let refusals = Refusals {
        packet: refusal,
        user: users.refusal(&user, &item_use),
    };
    commands.queue(move |world: &mut World| {
        let settled = settle(world, item_use, refusals);
        let request = UseItemOnRequest {
            entity,
            hand,
            target,
            held: settled.held,
            sequence,
            state: settled.state,
        };
        world.write_message(request);
        world.trigger(request);
    });
}

fn cursor_in_range(cursor: Vec3) -> bool {
    cursor
        .to_array()
        .iter()
        .all(|value| (LOWEST_CURSOR..=HIGHEST_CURSOR).contains(value))
}

fn is_outside_heights(world: &WorldView, dimension: Option<&InDimension>, pos: BlockPos) -> bool {
    dimension
        .and_then(|dimension| world.get(dimension.0))
        .is_some_and(|view| {
            let bounds = view.bounds();
            !(bounds.min.y..=bounds.max.y).contains(&pos.y)
        })
}

pub(crate) fn on_client_tick_end(
    received: On<Received<ServerboundClientTickEnd>>,
    mut clicks: Query<&mut Click>,
) {
    if received.packet().is_some()
        && let Ok(mut click) = clicks.get_mut(received.entity)
    {
        let next = click.after_client_tick();
        click.set_if_neq(next);
    }
}

struct Settled {
    state: UseItemState,
    held: bool,
}

fn settle(world: &mut World, item_use: ItemUse, refusals: Refusals) -> Settled {
    let ItemUse { entity, hand, .. } = item_use;
    let previous = world.get::<Click>(entity).copied();
    let mut click = previous
        .unwrap_or_default()
        .with_step(Step::of(hand, item_use.step));
    let rate = click.is_over_limit().then_some(UseItemRefusal::Rate);
    let state = if let Some(refusal) = refusals.packet.or(rate) {
        UseItemState::Refused(refusal)
    } else if click.is_claimed() {
        UseItemState::Claimed
    } else if let Some(refusal) = refusals.user {
        UseItemState::Refused(refusal)
    } else {
        ask(
            world,
            ItemUse {
                held: click.is_held(),
                ..item_use
            },
        )
    };
    if state == UseItemState::Claimed {
        click = click.with_claim();
    }
    if let Some(mut current) = world.get_mut::<Click>(entity) {
        current.set_if_neq(click);
    }
    if is_mispredicted(world, entity, hand, state) {
        let slot = hand_slot(world.get::<Selected>(entity), hand);
        if let Some(mut mispredicted) = world.get_mut::<MispredictedSlots>(entity) {
            let next = mispredicted.with_slot(slot);
            mispredicted.set_if_neq(next);
        }
    }
    Settled {
        state,
        held: click.is_held(),
    }
}

fn ask(world: &mut World, item_use: ItemUse) -> UseItemState {
    let mut check = UseItemCheck::new(item_use);
    world.trigger_ref(&mut check);
    world.flush();
    if check.is_denied() {
        return UseItemState::Refused(UseItemRefusal::Denied);
    }
    let mut claim = UseItemClaim::new(item_use);
    world.trigger_ref(&mut claim);
    world.flush();
    if claim.is_claimed() {
        UseItemState::Claimed
    } else {
        UseItemState::Open
    }
}

fn is_mispredicted(world: &World, entity: Entity, hand: Hand, state: UseItemState) -> bool {
    match state {
        UseItemState::Open
        | UseItemState::Refused(UseItemRefusal::EmptyHand | UseItemRefusal::Sequence) => false,
        UseItemState::Refused(_) => true,
        UseItemState::Claimed => world
            .get::<ActiveUse>(entity)
            .and_then(ActiveUse::get)
            .is_none_or(|item| item.hand != hand),
    }
}
