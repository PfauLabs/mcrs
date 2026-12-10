use mcrs_minecraft_item_component::Bees;
use mcrs_minecraft_item_component::Builtin;
use mcrs_minecraft_item_component::BundleContents;
use mcrs_minecraft_item_component::ChargedProjectiles;
use mcrs_minecraft_item_component::EnchantmentGlintOverride;
use mcrs_minecraft_item_component::ItemComponent;
use mcrs_minecraft_item_component::MapId;
use mcrs_minecraft_item_component::Profile;
use mcrs_minecraft_item_component::RepairCost;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::Values;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_stack::StackView;
use mcrs_minecraft_item_stack::StackWithTable;
use mcrs_minecraft_item_table::ItemTable;

use mcrs_minecraft_item::data_component_type_keys::DataComponentType;

#[derive(Clone, Copy, Debug)]
pub(crate) enum ComponentHolder<'a> {
    Empty,
    Stack(StackWithTable<'a, ItemTable>),
}

impl Values for ComponentHolder<'_> {
    fn value(&self, component: ComponentType) -> Option<ValueRef<'_>> {
        match self {
            Self::Empty => None,
            Self::Stack(view) => view.value(component),
        }
    }
}

impl ComponentHolder<'_> {
    pub(crate) fn get<T: ItemComponent>(&self) -> Option<&T> {
        match self {
            Self::Empty => None,
            Self::Stack(view) => view.get(),
        }
    }

    pub(crate) fn has(self, kind: DataComponentType) -> bool {
        match kind {
            DataComponentType::RepairCost => self.get::<RepairCost>().is_some(),
            DataComponentType::MapId => self.get::<MapId>().is_some(),
            DataComponentType::Profile => self.get::<Profile>().is_some(),
            DataComponentType::EnchantmentGlintOverride => {
                self.get::<EnchantmentGlintOverride>().is_some()
            }
            DataComponentType::Bees => self.get::<Bees>().is_some(),
            DataComponentType::BundleContents => self.get::<BundleContents>().is_some(),
            DataComponentType::ChargedProjectiles => self.get::<ChargedProjectiles>().is_some(),
            other => self.value(ComponentType(other.id().number())).is_some(),
        }
    }

    pub(crate) fn has_equal_bytes(self, component: ComponentType, expected: &[u8]) -> bool {
        let held = self.value(component);
        let expected = ValueRef::new(&SHAPES, component, expected);
        match (held, expected) {
            (Some(held), Some(expected)) => ValueView::same(held, expected),
            _ => false,
        }
    }

    pub(crate) fn has_equal(self, expected: &Builtin) -> bool {
        match expected {
            Builtin::RepairCost(value) => self.get() == Some(value),
            Builtin::MapId(value) => self.get() == Some(value),
            Builtin::Profile(value) => self.get() == Some(value),
            Builtin::EnchantmentGlintOverride(value) => self.get() == Some(value),
            Builtin::Bees(value) => self.get() == Some(value),
            Builtin::BundleContents(value) => self.get() == Some(value),
            Builtin::ChargedProjectiles(value) => self.get() == Some(value),
        }
    }
}
