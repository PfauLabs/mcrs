use bevy_ecs::component::Component;
use mcrs_minecraft_inventory_client_view::ClientView;
use mcrs_minecraft_inventory_client_view::StateId;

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

    pub(crate) fn view_mut(&mut self) -> &mut ClientView {
        &mut self.view
    }
}
