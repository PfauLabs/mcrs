use alloc::boxed::Box;
use mcrs_minecraft_nbt::Compare;

use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::shapes::SHAPES;

use crate::OpaqueComponent;

#[derive(Clone, Debug, PartialEq)]
pub struct Prototype {
    opaque: Box<[OpaqueComponent]>,
}

impl Prototype {
    #[must_use]
    pub fn new(opaque: Box<[OpaqueComponent]>) -> Self {
        Self { opaque }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.opaque.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.opaque.is_empty()
    }

    pub fn opaque(&self) -> impl ExactSizeIterator<Item = &OpaqueComponent> {
        self.opaque.iter()
    }

    #[must_use]
    pub fn opaque_value(&self, component: ComponentType) -> Option<&[u8]> {
        self.opaque
            .iter()
            .find(|opaque| opaque.type_id == component.0)
            .map(|opaque| opaque.value.as_slice())
    }

    #[must_use]
    pub fn opaque_same(&self, component: ComponentType, bytes: &[u8]) -> bool {
        let Some(base) = self.opaque_value(component) else {
            return false;
        };
        match (
            ValueRef::new(&SHAPES, component, bytes),
            ValueRef::new(&SHAPES, component, base),
        ) {
            (Some(value), Some(base)) => ValueView::same(value, base, &mut Compare::default()),
            _ => false,
        }
    }
}
