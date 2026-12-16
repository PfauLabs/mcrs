use bevy_ecs::message::Messages;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_block_update::BlockChange;
use mcrs_minecraft_engine_column_lifecycle::OwnedColumns;

use mcrs_minecraft_engine_block::{BlockMail, BlockOutbox};
use mcrs_minecraft_engine_bus::PlayerView;
use mcrs_minecraft_engine_column_streams::{TicketMail, TicketUpdate};
use mcrs_minecraft_engine_columns::{ColumnStoreLink, ColumnStoreMail};
use mcrs_minecraft_engine_player_flow::Crossing;

#[derive(Debug, Default)]
pub struct CellMail {
    pub(crate) tickets: Vec<TicketUpdate>,
    pub(crate) halo: Vec<BlockChange>,
    pub(crate) crossings: Vec<Crossing>,
    pub(crate) views: Vec<PlayerView>,
    pub(crate) blocks: BlockMail,
    pub(crate) store: ColumnStoreMail,
}

impl CellMail {
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.tickets.is_empty()
            && self.halo.is_empty()
            && self.crossings.is_empty()
            && self.views.is_empty()
            && self.blocks.is_empty()
            && self.store.is_empty()
    }

    pub(crate) fn append(&mut self, other: &mut Self) {
        self.tickets.append(&mut other.tickets);
        self.halo.append(&mut other.halo);
        self.crossings.append(&mut other.crossings);
        self.views.append(&mut other.views);
        self.blocks.append(&mut other.blocks);
        self.store.append(&mut other.store);
    }
}

#[derive(Resource, Debug, Default)]
pub(crate) struct CellInbox(pub(crate) CellMail);

#[derive(Resource, Debug, Default)]
pub(crate) struct CellOutbox(pub(crate) CellMail);

pub(crate) fn take_cell_mail(world: &mut World, mail: &mut CellMail) {
    if let Some(mut outbox) = world.get_resource_mut::<CellOutbox>() {
        mail.append(&mut outbox.0);
    }
    if let Some(mut outbox) = world.get_resource_mut::<BlockOutbox>() {
        outbox.take_mail(&mut mail.blocks);
    }
    mcrs_minecraft_engine_player_flow::cross_players(world, &mut mail.crossings);
    if let Some(mut tickets) = world.get_resource_mut::<TicketMail>() {
        tickets.take_mail(&mut mail.tickets);
    }
    if let Some(mut store) = world.get_resource_mut::<ColumnStoreLink>() {
        store.take_mail(&mut mail.store);
    }
    if world.contains_resource::<OwnedColumns>()
        && let Some(views) = world.get_resource::<Messages<PlayerView>>()
    {
        mail.views
            .extend(views.iter_current_update_messages().copied());
    }
}
