use bevy_ecs::entity::Entity;
use bevy_ecs::message::Message;
use mcrs_minecraft_inventory_client_view::ViewSlot;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Entry {
    Menu(u16),
    Cursor,
}

impl Entry {
    pub(crate) fn view_slot(self) -> ViewSlot {
        match self {
            Self::Menu(index) => ViewSlot::Menu(usize::from(index)),
            Self::Cursor => ViewSlot::Cursor,
        }
    }
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SyncWork {
    Entry { menu: Entity, entry: Entry },
    Menu { menu: Entity },
    Resend { menu: Entity },
}
