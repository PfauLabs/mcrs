use bevy_ecs::component::Component;
use mcrs_minecraft_inventory_client_view::ClientView;
use mcrs_minecraft_inventory_client_view::SlotView;
use mcrs_minecraft_inventory_client_view::StateId;
use mcrs_minecraft_inventory_client_view::ViewSlot;
use mcrs_minecraft_item_stack::ItemStack;

#[derive(Component, Clone, Debug)]
pub struct MenuSync {
    state_id: StateId,
    view: ClientView,
}

impl MenuSync {
    pub(crate) fn new(len: u16) -> Self {
        Self {
            state_id: StateId::INITIAL,
            view: ClientView::new(usize::from(len)),
        }
    }

    #[must_use]
    pub fn state_id(&self) -> StateId {
        self.state_id
    }

    pub(crate) fn advance_state_id(&mut self) -> StateId {
        self.state_id = self.state_id.next();
        self.state_id
    }

    #[must_use]
    pub fn view(&self) -> &ClientView {
        &self.view
    }

    pub(crate) fn know(&mut self, slot: ViewSlot, stack: Option<ItemStack>) {
        if let Some(view) = self.view.entry_mut(slot) {
            *view = SlotView::Stack(stack);
        }
    }

    pub(crate) fn forget_entry(&mut self, entry: u16) {
        if let Some(view) = self.view.entry_mut(ViewSlot::Menu(usize::from(entry))) {
            *view = SlotView::Unknown;
        }
    }

    pub(crate) fn view_mut(&mut self) -> &mut ClientView {
        &mut self.view
    }
}
