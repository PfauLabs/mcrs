use alloc::vec::Vec;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::{DeferredWorld, World};
use mcrs_minecraft_environment::WorldClocks;

use crate::command_completed::CommandCompleted;
use crate::command_handoff::CommandHandoff;
use crate::shutdown_request::ShutdownRequest;
use mcrs_minecraft_engine_access::{BanList, EditBans, EditWhitelist, Whitelist};
use mcrs_minecraft_engine_bus::EditClock;
use mcrs_minecraft_engine_player_flow::OrderedPlayer;
use mcrs_minecraft_engine_shared::{EditOps, OpList, ServerEdit, apply_edit};

#[derive(Resource, Default)]
pub struct DimMail {
    pub orders: Vec<OrderedPlayer>,
    pub clock_edits: Vec<EditClock>,
    pub whitelist_edits: Vec<EditWhitelist>,
    pub ban_edits: Vec<EditBans>,
    pub ops_edits: Vec<EditOps>,
    pub server_edits: Vec<ServerEdit>,
    pub handoffs: Vec<CommandHandoff>,
    pub completions: Vec<CommandCompleted>,
    pub shutdown: Option<ShutdownRequest>,
}

impl DimMail {
    pub fn order(&mut self, order: OrderedPlayer) {
        self.orders.push(order);
    }

    pub fn hand_off(&mut self, handoff: CommandHandoff) {
        self.handoffs.push(handoff);
    }

    pub fn complete(&mut self, completed: CommandCompleted) {
        self.completions.push(completed);
    }
}

pub fn edit_clock(world: &mut World, edit: EditClock) {
    if let Some(mut clocks) = world.get_resource_mut::<WorldClocks>()
        && let Some(state) = clocks.get_mut(edit.clock)
    {
        state.apply(edit.edit);
    }
    world
        .get_resource_or_init::<DimMail>()
        .clock_edits
        .push(edit);
}

pub fn edit_whitelist(world: &mut World, edit: EditWhitelist) {
    if edit != EditWhitelist::Reload
        && let Some(mut whitelist) = world.get_resource_mut::<Whitelist>()
    {
        whitelist.apply(&edit);
    }
    world
        .get_resource_or_init::<DimMail>()
        .whitelist_edits
        .push(edit);
}

pub fn edit_bans(world: &mut World, edit: EditBans) {
    if let Some(mut bans) = world.get_resource_mut::<BanList>() {
        bans.apply(&edit);
    }
    world.get_resource_or_init::<DimMail>().ban_edits.push(edit);
}

pub fn edit_ops(world: &mut World, edit: EditOps) {
    if let Some(mut ops) = world.get_resource_mut::<OpList>() {
        ops.apply(&edit);
    }
    world.get_resource_or_init::<DimMail>().ops_edits.push(edit);
}

pub fn edit_server(world: &mut World, edit: ServerEdit) {
    apply_edit(DeferredWorld::from(&mut *world), edit);
    world
        .get_resource_or_init::<DimMail>()
        .server_edits
        .push(edit);
}

pub fn request_shutdown(world: &mut World, request: ShutdownRequest) {
    world
        .get_resource_or_init::<DimMail>()
        .shutdown
        .get_or_insert(request);
}
