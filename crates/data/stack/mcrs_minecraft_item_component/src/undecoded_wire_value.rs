use alloc::vec::Vec;

use mcrs_minecraft_item_component_key::component_type::ComponentType;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UndecodedWireValue {
    component: ComponentType,
    bytes: Vec<u8>,
}

impl UndecodedWireValue {
    #[must_use]
    pub fn new(component: ComponentType, bytes: Vec<u8>) -> Self {
        Self { component, bytes }
    }

    #[must_use]
    pub fn component(&self) -> ComponentType {
        self.component
    }

    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}
