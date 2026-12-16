use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;

use mcrs_minecraft_engine_block::{BlockMail, BlockOutbox};

#[derive(Debug, Default)]
pub struct CellMail {
    pub(crate) blocks: BlockMail,
}

impl CellMail {
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    pub(crate) fn append(&mut self, other: &mut Self) {
        self.blocks.append(&mut other.blocks);
    }
}

#[derive(Resource, Debug, Default)]
pub(crate) struct CellInbox(pub(crate) CellMail);

pub(crate) fn take_cell_mail(world: &mut World, mail: &mut CellMail) {
    if let Some(mut outbox) = world.get_resource_mut::<BlockOutbox>() {
        outbox.take_mail(&mut mail.blocks);
    }
}
