use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::query::{QueryData, With, Without};
use bevy_ecs::system::{Commands, Query, Res, SystemParam};
use bevy_ecs::world::World;
use glam::{DVec3, Vec3};
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_entity::{Rotation, Transform};
use mcrs_minecraft_engine_entity_motion_replication::{EntityTarget, EntityTargets};
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_player_state::{PlayerBody, UnloadedClient};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundClientTickEnd, ServerboundInteract, ServerboundUseItem, ServerboundUseItemOn,
};

use crate::active_use::{ActiveUse, ItemInUse};
use crate::click::{Click, Step};
use crate::correction::Correction;
use crate::end_use::cancelled;
use crate::hand_slot::hand_stack;
use crate::item_cooldowns::ItemCooldowns;
use crate::item_use::{
    Claim, ItemUse, UseEntityRequest, UseItemCheck, UseItemOnRequest, UseItemRefusal,
    UseItemRequest, UseItemState, UseTarget, UsedBlock, UsedEntity,
};

const LOWEST_CURSOR: f32 = -0.5;
const HIGHEST_CURSOR: f32 = 1.5;
const REACH_MARGIN: f64 = 3.0;

#[derive(QueryData)]
pub(crate) struct User {
    transform: &'static Transform,
    body: PlayerBody,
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
        let range = self.body.attributes.map_or(
            Attribute::EntityInteractionRange.definition().default,
            |attributes| {
                attributes
                    .instances()
                    .value_or_default(Attribute::EntityInteractionRange)
            },
        );
        let limit = range + REACH_MARGIN;
        let eye = self.body.dimensions().eye(self.transform.translation);
        let nearest = eye.max(target.bounds.min).min(target.bounds.max);
        [nearest, point]
            .iter()
            .all(|&place| eye.distance_squared(place) < limit * limit)
    }
}

#[derive(SystemParam)]
pub(crate) struct Users<'w, 's> {
    users: Query<'w, 's, User, (With<Owner>, Without<UnloadedClient>, Without<Dying>)>,
    stacks: Option<Stacks<'w, 's>>,
    clock: Res<'w, BirthClock>,
}

impl Users<'_, '_> {
    fn refusal(&self, user: &UserItem<'_, '_>, step: Step) -> Option<UseItemRefusal> {
        let hand = step.hand();
        if step != Step::MainTarget && user.stack(hand).is_none() {
            return Some(UseItemRefusal::EmptyHand);
        }
        if user.mode.is_some_and(|mode| mode.0 == GameMode::Spectator) {
            return Some(UseItemRefusal::Spectator);
        }
        user.stack(hand)
            .zip(self.stacks.as_ref())
            .and_then(|(stack, stacks)| stacks.view(stack))
            .is_some_and(|stack| user.cooldowns.is_active(&stack, self.clock.0))
            .then_some(UseItemRefusal::Cooldown)
    }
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
    let step = Step::target(hand);
    let refusal = if !target.alive || target.spectator || used.entity == entity {
        Some(UseItemRefusal::Target)
    } else if user.reaches(&target, used.point) {
        users.refusal(&user, step)
    } else {
        Some(UseItemRefusal::Reach)
    };
    let item_use = ItemUse {
        entity,
        hand,
        stack: user.stack(hand),
        target: Some(UseTarget::Entity(used)),
        rotation: user.transform.rotation,
        held: false,
    };
    commands.queue(move |world: &mut World| {
        let settled = settle(world, step, item_use, refusal);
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
    let step = Step::item(hand);
    let refusal = if sequence.0 < 0 {
        Some(UseItemRefusal::Sequence)
    } else if look.yaw.is_finite() && look.pitch.is_finite() {
        users.refusal(&user, step)
    } else {
        Some(UseItemRefusal::Look)
    };
    let item_use = ItemUse {
        entity,
        hand,
        stack: user.stack(hand),
        target: None,
        rotation: Rotation::new(look.yaw, look.pitch),
        held: false,
    };
    commands.queue(move |world: &mut World| {
        let settled = settle(world, step, item_use, refusal);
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
    let step = Step::target(hand);
    let refusal = if sequence.0 < 0 {
        Some(UseItemRefusal::Sequence)
    } else if cursor_in_range(target.cursor)
        && user
            .body
            .reaches_block(user.transform.translation, target.pos)
    {
        users.refusal(&user, step)
    } else {
        Some(UseItemRefusal::Reach)
    };
    let item_use = ItemUse {
        entity,
        hand,
        stack: user.stack(hand),
        target: Some(UseTarget::Block(target)),
        rotation: user.transform.rotation,
        held: false,
    };
    commands.queue(move |world: &mut World| {
        let settled = settle(world, step, item_use, refusal);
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

fn settle(
    world: &mut World,
    step: Step,
    item_use: ItemUse,
    refusal: Option<UseItemRefusal>,
) -> Settled {
    let ItemUse { entity, hand, .. } = item_use;
    let previous = world.get::<Click>(entity).copied();
    let mut click = previous.unwrap_or_default().with_step(step);
    let refusal = click
        .is_over_limit()
        .then_some(UseItemRefusal::Rate)
        .or(refusal);
    let state = match (refusal, click.answer(hand)) {
        (Some(refusal), _) => UseItemState::Refused(refusal),
        (None, Some(answer)) => answer,
        (None, None) => {
            let mut check = UseItemCheck::new(ItemUse {
                held: click.is_held(),
                ..item_use
            });
            world.trigger_ref(&mut check);
            world.flush();
            let claim = check.claimed();
            click = click.with_check(hand, claim.is_some());
            if let Some(Claim::Lasting(stack)) = claim {
                start(world, entity, hand, stack);
            }
            if claim.is_some() {
                UseItemState::Claimed
            } else {
                UseItemState::Open
            }
        }
    };
    if let Some(mut current) = world.get_mut::<Click>(entity) {
        current.set_if_neq(click);
    }
    if is_mispredicted(world, entity, hand, state) {
        world.trigger(Correction { entity, hand });
    }
    Settled {
        state,
        held: click.is_held(),
    }
}

fn start(world: &mut World, entity: Entity, hand: Hand, stack: Entity) {
    let now = *world.resource::<BirthClock>();
    let Some(mut active) = world.get_mut::<ActiveUse>(entity) else {
        return;
    };
    let last = active.get();
    active.set_if_neq(ActiveUse::new(ItemInUse {
        hand,
        stack,
        start: now.0,
    }));
    if let Some(last) = last {
        world.trigger(cancelled(entity, last, now));
        world.flush();
    }
}

fn is_mispredicted(world: &World, entity: Entity, hand: Hand, state: UseItemState) -> bool {
    match state {
        UseItemState::Open | UseItemState::Refused(UseItemRefusal::EmptyHand) => false,
        UseItemState::Refused(_) => true,
        UseItemState::Claimed => world
            .get::<ActiveUse>(entity)
            .and_then(ActiveUse::get)
            .is_none_or(|item| item.hand != hand),
    }
}
