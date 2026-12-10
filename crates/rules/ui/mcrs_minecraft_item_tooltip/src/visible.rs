use mcrs_minecraft_item_component::BuiltinKey;
use mcrs_minecraft_item_component::ItemComponent;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::Values;
use mcrs_minecraft_item_stack::StackView;
use mcrs_minecraft_item_stack::StackWithTable;
use mcrs_minecraft_item_table::ItemTable;

use crate::tooltip_display::TooltipDisplay;

pub(crate) struct Visible<'a, N> {
    pub(crate) view: StackWithTable<'a, ItemTable>,
    pub(crate) names: &'a N,
    pub(crate) display: Option<TooltipDisplay<'a>>,
}

impl<N: NameLookup> Visible<'_, N> {
    pub(crate) fn component<T: ItemComponent>(&self) -> Option<&T> {
        if self.shown(T::builtin_key()?) {
            self.view.get::<T>()
        } else {
            None
        }
    }

    pub(crate) fn held<'a, T: Typed<'a>>(&'a self) -> Option<T> {
        if self.shows(T::TYPE) {
            mcrs_minecraft_item_shape::Holds::get(&self.view)
        } else {
            None
        }
    }

    pub(crate) fn holds(&self, kind: DataComponentType) -> bool {
        self.view.value(ComponentType(kind.id().number())).is_some()
    }

    pub(crate) fn shows(&self, component: ComponentType) -> bool {
        !self.display.is_some_and(|display| display.hides(component))
    }

    pub(crate) fn shown(&self, key: BuiltinKey) -> bool {
        key.location()
            .and_then(|name| self.names.id(NameTable::DataComponentType, name))
            .is_none_or(|id| self.shows(ComponentType(id)))
    }
}
