use alloc::vec::Vec;

use crate::BuiltinKey;
use crate::patch_key::PatchKey;
use mcrs_minecraft_item_component_key::component_type::ComponentType;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UndecodedWireValue {
    component: ComponentType,
    builtin: Option<BuiltinKey>,
    bytes: Vec<u8>,
}

impl UndecodedWireValue {
    #[must_use]
    pub fn new(component: ComponentType, builtin: Option<BuiltinKey>, bytes: Vec<u8>) -> Self {
        Self {
            component,
            builtin,
            bytes,
        }
    }

    #[must_use]
    pub fn component(&self) -> ComponentType {
        self.component
    }

    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub(crate) fn key(&self) -> PatchKey<'static> {
        match self.builtin {
            Some(key) => PatchKey::Builtin(key),
            None => PatchKey::UndecodedWire(self.component),
        }
    }
}
