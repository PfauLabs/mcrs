use alloc::boxed::Box;

use mcrs_minecraft_item_component::Builtin;
use mcrs_minecraft_item_component::BuiltinKey;
use mcrs_minecraft_item_component::ItemComponent;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::shapes::SHAPES;

use crate::OpaqueComponent;

#[derive(Clone, Debug, PartialEq)]
pub struct Prototype {
    components: Box<[Builtin]>,
    opaque: Box<[OpaqueComponent]>,
    slots: [Option<u16>; BuiltinKey::COUNT],
}

impl Prototype {
    #[must_use]
    pub fn new(components: Box<[Builtin]>) -> Self {
        Self::with_opaque(components, Box::new([]))
    }

    #[must_use]
    pub fn with_opaque(components: Box<[Builtin]>, opaque: Box<[OpaqueComponent]>) -> Self {
        let mut slots = [None; BuiltinKey::COUNT];
        for (index, component) in components.iter().enumerate() {
            if let Some(slot) = slots.get_mut(component.key().index())
                && slot.is_none()
            {
                *slot = u16::try_from(index).ok();
            }
        }
        Self {
            components,
            opaque,
            slots,
        }
    }

    #[must_use]
    pub fn get<T: ItemComponent>(&self) -> Option<&T> {
        T::from_builtin(self.builtin(T::builtin_key()?)?)
    }

    #[must_use]
    pub fn builtin(&self, key: BuiltinKey) -> Option<&Builtin> {
        let slot = (*self.slots.get(key.index())?)?;
        self.components.get(usize::from(slot))
    }

    #[must_use]
    pub fn contains(&self, key: BuiltinKey) -> bool {
        self.slots.get(key.index()).is_some_and(Option::is_some)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.components.len().saturating_add(self.opaque.len())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.components.is_empty() && self.opaque.is_empty()
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &Builtin> {
        self.components.iter()
    }
}

impl Prototype {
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
            (Some(value), Some(base)) => ValueView::same(value, base),
            _ => false,
        }
    }
}
