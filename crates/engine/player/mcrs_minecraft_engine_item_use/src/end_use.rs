use bevy_ecs::change_detection::{DetectChangesMut, Mut};
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::{Add, Despawn};
use bevy_ecs::observer::On;
use bevy_ecs::query::{Changed, Or};
use bevy_ecs::system::{Commands, Populated, Query, Res};
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_engine_tick::BirthClock;
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPlayerAction;

use crate::active_use::{ActiveUse, ItemInUse, ItemUseCancelled, ItemUseReleased};
use crate::click::Click;
use crate::hand_slot::hand_stack;

type HandsChanged = Or<(Changed<Slots>, Changed<Selected>)>;

pub(crate) fn on_player_action(
    received: On<Received<ServerboundPlayerAction>>,
    mut users: Query<(&mut ActiveUse, Option<&Slots>, Option<&Selected>)>,
    clock: Res<BirthClock>,
    mut commands: Commands,
) {
    let Some(packet) = received.packet() else {
        return;
    };
    let entity = received.entity;
    let Ok((active, slots, selected)) = users.get_mut(entity) else {
        return;
    };
    let releases = match packet.action {
        PlayerAction::ReleaseUseItem => true,
        PlayerAction::CancelUseItem | PlayerAction::SwapItemWithOffhand => false,
        _ => return,
    };
    let Some(item) = finish(active) else {
        return;
    };
    if releases && hand_stack(slots, selected, item.hand) == Some(item.stack) {
        commands.trigger(ItemUseReleased {
            entity,
            hand: item.hand,
            stack: item.stack,
            ticks: clock.0.saturating_sub(item.start),
        });
    } else {
        commands.trigger(cancelled(entity, item, *clock));
    }
}

pub(crate) fn cancel_on_death(
    dying: On<Add<Dying>>,
    mut users: Query<&mut ActiveUse>,
    clock: Res<BirthClock>,
    mut commands: Commands,
) {
    let entity = dying.event().entity;
    if let Some(item) = users.get_mut(entity).ok().and_then(finish) {
        commands.trigger(cancelled(entity, item, *clock));
    }
}

pub(crate) fn cancel_on_leave(
    left: On<Despawn<ActiveUse>>,
    users: Query<&ActiveUse>,
    clock: Res<BirthClock>,
    mut commands: Commands,
) {
    let entity = left.event().entity;
    if let Some(item) = users.get(entity).ok().and_then(ActiveUse::get) {
        commands.trigger(cancelled(entity, item, *clock));
    }
}

pub(crate) fn cancel_lost_stacks(
    mut users: Populated<(Entity, &mut ActiveUse, Option<&Slots>, Option<&Selected>), HandsChanged>,
    clock: Res<BirthClock>,
    mut commands: Commands,
) {
    for (entity, active, slots, selected) in &mut users {
        if active
            .get()
            .is_some_and(|item| hand_stack(slots, selected, item.hand) != Some(item.stack))
            && let Some(item) = finish(active)
        {
            commands.trigger(cancelled(entity, item, *clock));
        }
    }
}

pub(crate) fn open_the_next_tick(mut clicks: Populated<&mut Click, Changed<Click>>) {
    for mut click in &mut clicks {
        let next = click.after_server_tick();
        click.set_if_neq(next);
    }
}

fn finish(mut active: Mut<ActiveUse>) -> Option<ItemInUse> {
    active.get()?;
    active.finish()
}

pub(crate) const fn cancelled(
    entity: Entity,
    item: ItemInUse,
    now: BirthClock,
) -> ItemUseCancelled {
    ItemUseCancelled {
        entity,
        hand: item.hand,
        stack: item.stack,
        ticks: now.0.saturating_sub(item.start),
    }
}
