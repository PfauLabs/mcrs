use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::EntryKey;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_shape::StackRef;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::Values;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::MaxStackSize;
use mcrs_minecraft_item_stack::PatchEntry;

use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Prototypes;

#[derive(Debug)]
pub struct StackWithTable<'a, P: ?Sized> {
    kind: Kind,
    count: Count,
    patch: &'a [PatchEntry],
    stored: Option<StackRef<'a>>,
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
            stored: None,
            table,
        }
    }

    #[must_use]
    pub fn of_stored(stack: StackRef<'a>, table: &'a P) -> Option<Self> {
        Some(Self {
            kind: Kind(u16::try_from(stack.item()).ok()?),
            count: u8::try_from(stack.count()).ok().and_then(Count::new)?,
            patch: &[],
            stored: Some(stack),
            table,
        })
    }

    #[must_use]
    pub fn patch(&self) -> &'a [PatchEntry] {
        self.patch
    }

    #[must_use]
    pub fn table(&self) -> &'a P {
        self.table
    }

    #[must_use]
    pub fn kind(&self) -> Kind {
        self.kind
    }

    #[must_use]
    pub fn count(&self) -> u32 {
        u32::from(self.count.get())
    }

    #[must_use]
    pub fn max_stack_size(&self) -> u8 {
        MaxStackSize::capacity(Holds::get(self))
    }
}

impl<P: Prototypes + ?Sized> Values for StackWithTable<'_, P> {
    fn value(&self, component: ComponentType) -> Option<ValueRef<'_>> {
        if let Some(stored) = self.stored {
            let held = stored.values().flatten().find_map(|(key, value)| {
                matches!(key, EntryKey::Component(held) if held == component).then_some(value)
            });
            if held.is_some() {
                return held;
            }
            if stored
                .removals()
                .flatten()
                .any(|removed| removed == i32::from(component.0))
            {
                return None;
            }
            let bytes = self.table.prototype(self.kind)?.opaque_value(component)?;
            return ValueRef::new(&SHAPES, component, bytes);
        }
        let entry = self.patch.iter().find(|entry| match entry {
            PatchEntry::Value(value) => value.component() == component,
            PatchEntry::Removal(removed) => *removed == component,
            PatchEntry::Unknown(_) => false,
        });
        let bytes = match entry {
            Some(PatchEntry::Value(value)) => value.bytes(),
            Some(_) => return None,
            None => self.table.prototype(self.kind)?.opaque_value(component)?,
        };
        ValueRef::new(&SHAPES, component, bytes)
    }
}
