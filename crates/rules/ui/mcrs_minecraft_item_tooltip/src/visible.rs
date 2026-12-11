use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::Values;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackWithTable;

use crate::tooltip_display::TooltipDisplay;

pub(crate) struct Visible<'a> {
    pub(crate) view: StackWithTable<'a, ItemTable>,
    pub(crate) display: Option<TooltipDisplay<'a>>,
}

impl Visible<'_> {
    pub(crate) fn value(&self, kind: DataComponentType) -> Option<ValueRef<'_>> {
        let component = ComponentType(kind.id().number());
        if self.shows(component) {
            self.view.value(component)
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
}
