use bevy_ecs::component::Component;
use mcrs_minecraft_inventory_client_view::ClientView;
use mcrs_minecraft_inventory_client_view::StateId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseOrigin {
    Server,
    Client,
}

#[derive(Component, Clone, Debug)]
pub struct MenuSync {
    pub(crate) state_id: StateId,
    pub(crate) view: ClientView,
    pub(crate) container_id: u8,
    pub(crate) close_origin: CloseOrigin,
}

impl MenuSync {
    #[must_use]
    pub fn new(container_id: u8, len: u16) -> Self {
        Self {
            state_id: StateId::INITIAL,
            view: ClientView::new(usize::from(len)),
            container_id,
            close_origin: CloseOrigin::Server,
        }
    }

    #[must_use]
    pub fn state_id(&self) -> StateId {
        self.state_id
    }

    pub fn advance_state_id(&mut self) -> StateId {
        self.state_id = self.state_id.next();
        self.state_id
    }

    #[must_use]
    pub fn view(&self) -> &ClientView {
        &self.view
    }

    pub fn view_mut(&mut self) -> &mut ClientView {
        &mut self.view
    }

    #[must_use]
    pub fn close_origin(&self) -> CloseOrigin {
        self.close_origin
    }

    #[must_use]
    pub fn container_id(&self) -> u8 {
        self.container_id
    }
}
