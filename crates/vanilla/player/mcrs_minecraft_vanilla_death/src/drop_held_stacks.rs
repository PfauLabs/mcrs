use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::query::Changed;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_health::{Dying, RespawnRequest};
use mcrs_minecraft_engine_player_state::PlayerShape;
use mcrs_minecraft_engine_player_state::PlayerShapeItem;
use mcrs_minecraft_engine_session::DimPlayerIndex;
use mcrs_minecraft_engine_shared::InboundPlayerDespawn;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_item_entity::Cause;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_player_holders::PlayerHolders;
use mcrs_minecraft_vanilla_item_launch::ItemEntityCommandsExt;
use mcrs_minecraft_vanilla_item_launch::hand_launch;

type DeadPlayer<'a> = (
    &'a Dying,
    &'a PlayerHolders,
    &'a Transform,
    PlayerShape,
    Option<&'a EntityUuid>,
);

pub(crate) fn drop_held_at_removal(
    players: Query<DeadPlayer, (With<Player>, Changed<Dying>)>,
    holder_slots: Query<&Slots>,
    mut commands: Commands,
) {
    for (dying, holders, transform, shape, uuid) in &players {
        if dying.state().removes_corpse_now() {
            drop_held(
                &[holders.cursor, holders.craft_grid],
                transform,
                &shape,
                uuid,
                &holder_slots,
                commands.reborrow(),
            );
        }
    }
}

pub(crate) fn drop_held_at_respawn(
    mut requests: MessageReader<RespawnRequest>,
    players: Query<DeadPlayer, With<Player>>,
    holder_slots: Query<&Slots>,
    mut commands: Commands,
) {
    for request in requests.read() {
        drop_held_of_dead(request.player, &players, &holder_slots, commands.reborrow());
    }
}

pub(crate) fn drop_held_at_departure(
    mut departures: MessageReader<InboundPlayerDespawn>,
    index: Option<Res<DimPlayerIndex>>,
    players: Query<DeadPlayer, With<Player>>,
    holder_slots: Query<&Slots>,
    mut commands: Commands,
) {
    let Some(index) = index else {
        departures.clear();
        return;
    };
    for departure in departures.read() {
        if let Some(&player) = index.0.get(&departure.session) {
            drop_held_of_dead(player, &players, &holder_slots, commands.reborrow());
        }
    }
}

fn drop_held_of_dead(
    player: Entity,
    players: &Query<DeadPlayer, With<Player>>,
    holder_slots: &Query<&Slots>,
    commands: Commands<'_, '_>,
) {
    if let Ok((_, holders, transform, shape, uuid)) = players.get(player) {
        let emptied = [holders.cursor, holders.craft_grid];
        drop_held(&emptied, transform, &shape, uuid, holder_slots, commands);
    }
}

pub(crate) fn drop_held(
    holders: &[Entity],
    transform: &Transform,
    shape: &PlayerShapeItem,
    uuid: Option<&EntityUuid>,
    holder_slots: &Query<&Slots>,
    mut commands: Commands<'_, '_>,
) {
    let launch = hand_launch(
        *transform,
        shape.dimensions().eye_height,
        uuid.map_or(0, EntityUuid::as_u128),
        Cause::MenuRest,
    );
    for &holder in holders {
        let Ok(slots) = holder_slots.get(holder) else {
            continue;
        };
        for stack in slots.occupied() {
            commands.entity(stack).launch(launch);
        }
    }
}
