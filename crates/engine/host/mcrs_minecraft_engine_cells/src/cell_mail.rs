use bevy_ecs::message::Messages;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_block_update::BlockChange;
use mcrs_minecraft_engine_column_lifecycle::OwnedColumns;

use mcrs_minecraft_engine_block::{BlockMail, BlockOutbox};
use mcrs_minecraft_engine_bus::PlayerView;
use mcrs_minecraft_engine_columns::{ColumnStoreLink, ColumnStoreMail};

#[derive(Debug, Default)]
pub struct CellMail {
    pub(crate) halo: Vec<BlockChange>,
    pub(crate) views: Vec<PlayerView>,
    pub(crate) blocks: BlockMail,
    pub(crate) store: ColumnStoreMail,
}

impl CellMail {
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.halo.is_empty()
            && self.views.is_empty()
            && self.blocks.is_empty()
            && self.store.is_empty()
    }

    pub(crate) fn append(&mut self, other: &mut Self) {
        self.halo.append(&mut other.halo);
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
