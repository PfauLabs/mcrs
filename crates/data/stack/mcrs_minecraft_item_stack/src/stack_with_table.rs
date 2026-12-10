use mcrs_minecraft_item_component::Count;
use mcrs_minecraft_item_component::ItemComponent;
use mcrs_minecraft_item_component::ItemTemplate;
use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::Values;
use mcrs_minecraft_item_shape::shapes::SHAPES;

use crate::ItemStack;
use crate::Prototypes;
use crate::StackView;

#[derive(Debug)]
pub struct StackWithTable<'a, P: ?Sized> {
    kind: Kind,
    count: Count,
    patch: &'a [PatchEntry],
    table: &'a P,
}

impl<P: ?Sized> Clone for StackWithTable<'_, P> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<P: ?Sized> Copy for StackWithTable<'_, P> {}

impl<'a, P: Prototypes + ?Sized> StackWithTable<'a, P> {
    #[must_use]
    pub fn new(stack: &'a ItemStack, table: &'a P) -> Self {
        Self::of_template(stack.as_template(), table)
    }

    #[must_use]
    pub fn of_template(template: &'a ItemTemplate, table: &'a P) -> Self {
        Self::from_parts(template.kind, template.count, template.patch(), table)
    }

    #[must_use]
    pub fn from_parts(kind: Kind, count: Count, patch: &'a [PatchEntry], table: &'a P) -> Self {
        Self {
            kind,
            count,
            patch,
            table,
        }
    }

    #[must_use]
    pub fn patch(&self) -> &'a [PatchEntry] {
        self.patch
    }

    #[must_use]
    pub fn table(&self) -> &'a P {
        self.table
    }
}

impl<P: Prototypes + ?Sized> Values for StackWithTable<'_, P> {
    fn value(&self, component: ComponentType) -> Option<ValueRef<'_>> {
        let entry = self.patch.iter().find(|entry| match entry {
            PatchEntry::UndecodedWire(value) => value.component() == component,
            PatchEntry::UndecodedRemoval(removed) => *removed == component,
            _ => false,
        });
        let bytes = match entry {
            Some(PatchEntry::UndecodedWire(value)) => value.bytes(),
            Some(_) => return None,
            None => self.table.prototype(self.kind)?.opaque_value(component)?,
        };
        ValueRef::new(&SHAPES, component, bytes)
    }
}

impl<P: Prototypes + ?Sized> StackView for StackWithTable<'_, P> {
    fn kind(&self) -> Kind {
        self.kind
    }

    fn count(&self) -> u32 {
        u32::from(self.count.get())
    }

    fn get<T: ItemComponent>(&self) -> Option<&T> {
        match self.patch.iter().find(|entry| T::is_entry_of(entry)) {
            Some(PatchEntry::Value(value)) => T::from_builtin(value),
            Some(
                PatchEntry::Removal(_)
                | PatchEntry::Undecoded(_)
                | PatchEntry::UndecodedRemoval(_)
                | PatchEntry::UndecodedWire(_)
                | PatchEntry::Custom(_),
            ) => None,
            None => self.table.prototype(self.kind)?.get(),
        }
    }
}
