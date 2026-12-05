use alloc::boxed::Box;

use mcrs_minecraft_item_component::Builtin;
use mcrs_minecraft_item_component::BuiltinKey;
use mcrs_minecraft_item_component::ItemComponent;

#[derive(Clone, Debug, PartialEq)]
pub struct Prototype {
    components: Box<[Builtin]>,
    slots: [Option<u16>; BuiltinKey::COUNT],
}

impl Prototype {
    #[must_use]
    pub fn new(components: Box<[Builtin]>) -> Self {
        let mut slots = [None; BuiltinKey::COUNT];
        for (index, component) in components.iter().enumerate() {
            if let Some(slot) = slots.get_mut(component.key().index())
                && slot.is_none()
            {
                *slot = u16::try_from(index).ok();
            }
        }
        Self { components, slots }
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
        self.components.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.components.is_empty()
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &Builtin> {
        self.components.iter()
    }
}
