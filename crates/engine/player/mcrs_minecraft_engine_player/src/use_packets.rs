use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::query::{QueryData, With, Without};
use bevy_ecs::system::{Commands, Query, Res, SystemParam};
use bevy_ecs::world::World;
use glam::DVec3;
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
use mcrs_minecraft_inventory_player::OFF_HAND;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundClientTickEnd, ServerboundInteract, ServerboundUseItem, ServerboundUseItemOn,
};

use crate::click::{Click, Step};
use crate::item_cooldowns::ItemCooldowns;
use crate::item_use::{
    ItemUse, UseEntityRequest, UseItemCheck, UseItemRefusal, UseItemRequest, UseItemState,
    UsedEntity,
};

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
        let slot = match hand {
            Hand::Main => u16::from(self.selected.map_or(0, |selected| selected.0)),
            Hand::Off => OFF_HAND,
        };
        self.slots?.get(usize::from(slot))
    }

    fn uses(&self, hand: Hand) -> bool {
        hand == Hand::Main || self.stack(hand).is_some()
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
    fn refusal(&self, user: &UserItem<'_, '_>, hand: Hand) -> Option<UseItemRefusal> {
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
    let Some(user) = users.users.get(entity).ok().filter(|user| user.uses(hand)) else {
        return;
    };
    let Some(target) = targets.with_id(packet.entity_id.0) else {
        return;
    };
    let used = UsedEntity {
        entity: target.hit.entity,
        point: target.hit.position + packet.location.0,
    };
    let refusal = users.refusal(&user, hand).or_else(|| {
        if !target.alive || target.spectator || used.entity == entity {
            return Some(UseItemRefusal::Target);
        }
        (!user.reaches(&target, used.point)).then_some(UseItemRefusal::Reach)
    });
    let item_use = ItemUse {
        entity,
        hand,
        target: Some(used),
        rotation: user.transform.rotation,
        held: false,
    };
    commands.queue(move |world: &mut World| {
        let settled = settle(world, Step::target(hand), item_use, refusal);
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
    let refusal = if look.yaw.is_finite() && look.pitch.is_finite() {
        users.refusal(&user, hand)
    } else {
        Some(UseItemRefusal::Look)
    };
    let item_use = ItemUse {
        entity,
        hand,
        target: None,
        rotation: Rotation::new(look.yaw, look.pitch),
        held: false,
    };
    commands.queue(move |world: &mut World| {
        let settled = settle(world, Step::item(hand), item_use, refusal);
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
    mut clicks: Query<&mut Click>,
) {
    if let Some(packet) = received.packet()
        && let Ok(mut click) = clicks.get_mut(received.entity)
    {
        let next = click.with_step(Step::target(packet.hand));
        click.set_if_neq(next);
    }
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
    let previous = world.get::<Click>(item_use.entity).copied();
    let mut click = previous.unwrap_or_default().with_step(step);
    let state = match (refusal, click.answer(item_use.hand)) {
        (Some(refusal), _) => UseItemState::Refused(refusal),
        (None, Some(answer)) => answer,
        (None, None) => {
            let mut check = UseItemCheck::new(ItemUse {
                held: click.is_held(),
                ..item_use
            });
            world.trigger_ref(&mut check);
            world.flush();
            click = click.with_check(item_use.hand, check.is_claimed());
            if check.is_claimed() {
                UseItemState::Claimed
            } else {
                UseItemState::Open
            }
        }
    };
    if let Some(mut current) = world.get_mut::<Click>(item_use.entity) {
        current.set_if_neq(click);
    }
    Settled {
        state,
        held: click.is_held(),
    }
}
