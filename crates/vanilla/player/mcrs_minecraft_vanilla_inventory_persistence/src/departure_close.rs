use alloc::vec;
use alloc::vec::Vec;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::query::With;
use bevy_ecs::system::Commands;
use bevy_ecs::system::In;
use bevy_ecs::system::Query;
use bevy_ecs::system::Res;
use bevy_ecs::system::SystemParam;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_dimension::own_dimension_key;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_item::HolderCommandsExt;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player_flow::RespawnDepartureRequest;
use mcrs_minecraft_engine_player_flow::check_departure;
use mcrs_minecraft_engine_player_state::DepartureRequests;
use mcrs_minecraft_engine_session::DimPlayerIndex;
use mcrs_minecraft_engine_shared::{GameProfile, InboundPlayerDespawn};
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_inventory_file::PlayerItems;
use mcrs_minecraft_item_entity::Cause;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_player_holders::PlayerHolders;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_vanilla_inventory::apply_close_moves;
use mcrs_minecraft_vanilla_inventory::close_inventory_menu;
use mcrs_minecraft_vanilla_inventory::close_place;
use mcrs_minecraft_vanilla_inventory::eye_height_of;
use mcrs_minecraft_vanilla_inventory::from_holders;
use mcrs_minecraft_vanilla_item_launch::ItemEntityCommandsExt;
use mcrs_minecraft_vanilla_item_launch::hand_launch;

type DepartingPlayer = (
    &'static Slots,
    Option<&'static Selected>,
    Option<&'static PlayerHolders>,
    Option<&'static Transform>,
    Option<&'static Pose>,
    Option<&'static Attributes>,
    Option<&'static GameProfile>,
);

enum Departing {
    Leave(Entity),
    Written(RespawnDepartureRequest),
    Ordered(Entity),
}

#[derive(SystemParam)]
pub(crate) struct DepartureClose<'w, 's> {
    world: &'w World,
    commands: Commands<'w, 's>,
    table: Res<'w, ItemTable>,
    players: Query<'w, 's, DepartingPlayer, With<Player>>,
    holders: Query<'w, 's, &'static Slots>,
    stacks: Stacks<'w, 's>,
}

#[derive(SystemParam)]
pub(crate) struct CarriedItems<'w, 's> {
    players: Query<'w, 's, &'static PlayerHolders, With<Player>>,
    holders: Query<'w, 's, &'static Slots>,
}

impl CarriedItems<'_, '_> {
    fn is_held_by(&self, player: Entity) -> bool {
        let Ok(holders) = self.players.get(player) else {
            return false;
        };
        self.holders
            .iter_many([holders.cursor, holders.craft_grid])
            .flatten()
            .any(|slots| slots.occupied().next().is_some())
    }
}

pub(crate) fn close_at_leave(
    mut leaving: MessageReader<InboundPlayerDespawn>,
    index: Option<Res<DimPlayerIndex>>,
    carried: CarriedItems,
    mut commands: Commands,
) {
    let Some(index) = index else {
        return;
    };
    for left in leaving.read() {
        if let Some(&player) = index.0.get(&left.session)
            && carried.is_held_by(player)
        {
            commands.run_system_cached_with(close_departing, Departing::Leave(player));
        }
    }
}

pub(crate) fn close_at_dimension_change(
    mut written: MessageReader<RespawnDepartureRequest>,
    ordered: Option<Res<DepartureRequests>>,
    mut commands: Commands,
) {
    for request in written.read() {
        commands.run_system_cached_with(close_departing, Departing::Written(request.clone()));
    }
    for player in ordered.iter().flat_map(|ordered| ordered.players()) {
        commands.run_system_cached_with(close_departing, Departing::Ordered(player));
    }
}

pub(crate) fn departures_requested(requests: Option<Res<DepartureRequests>>) -> bool {
    requests.is_some_and(|requests| requests.players().next().is_some())
}

fn close_departing(In(departing): In<Departing>, carried: CarriedItems, mut close: DepartureClose) {
    let world = close.world;
    let player = match departing {
        Departing::Leave(player) => return close.close(player),
        Departing::Written(request) if own_dimension_key(world) == Some(&request.to) => return,
        Departing::Written(request) => request.player,
        Departing::Ordered(player) => player,
    };
    let departs = world
        .get_entity(player)
        .is_ok_and(|player| check_departure(player).is_ok());
    if departs && carried.is_held_by(player) {
        close.close(player);
    }
}

impl DepartureClose<'_, '_> {
    fn close(&mut self, player: Entity) {
        let Ok((slots, selected, Some(player_holders), transform, pose, attributes, profile)) =
            self.players.get(player)
        else {
            return;
        };
        let mut values = from_holders(
            slots,
            selected.map_or(0, |selected| selected.0),
            Some(player_holders),
            |holder| self.holders.get(holder).ok(),
            |stack| self.stacks.to_value(stack),
        );
        if !values.has_carried() {
            return;
        }
        let world = self.world;
        let place = |from, index| close_place(world, player, *player_holders, from, index);
        let moves = close_inventory_menu(&values, &self.table, place);
        let rests = apply_close_moves(&mut values, &moves);
        let transform = transform.copied().unwrap_or(Transform::IDENTITY);
        let source = profile.map_or(0, |profile| profile.id.as_u128());
        apply_close(self.commands.reborrow(), player, *player_holders, &values);
        drop_rests(
            self.commands.reborrow(),
            rests,
            transform,
            eye_height_of(pose, attributes),
            source,
        );
    }
}

fn apply_close(
    mut commands: Commands<'_, '_>,
    player: Entity,
    holders: PlayerHolders,
    values: &PlayerItems,
) {
    commands
        .entity(player)
        .load_inventory(values.slots.to_vec());
    commands.entity(holders.cursor).load_inventory(vec![None]);
    commands
        .entity(holders.craft_grid)
        .load_inventory(vec![None; values.craft_grid.len()]);
    commands
        .entity(holders.craft_result)
        .load_inventory(vec![None]);
}

fn drop_rests(
    mut commands: Commands<'_, '_>,
    rests: Vec<ItemStack>,
    transform: Transform,
    eye_height: f32,
    source: u128,
) {
    for rest in rests {
        commands.spawn_stack(rest).launch(hand_launch(
            transform,
            eye_height,
            source,
            Cause::MenuRest,
        ));
    }
}
