use alloc::vec::Vec;

use mcrs_minecraft_item_component::Count;
use mcrs_minecraft_item_component::ItemComponent;
use mcrs_minecraft_item_component::ItemTemplate;
use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component::UndecodedWireValue;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::SavedSeed;
use mcrs_minecraft_item_shape::TypedWrite;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::shapes::SHAPES;

use crate::Prototype;
use crate::Prototypes;
use crate::SavedError;

#[derive(Clone, Debug, Hash)]
pub struct ItemStack {
    template: ItemTemplate,
}

impl ItemStack {
    #[must_use]
    pub fn new(kind: Kind, count: Count) -> Self {
        Self {
            template: ItemTemplate::new(kind, count),
        }
    }

    #[must_use]
    pub fn normalize(mut template: ItemTemplate, prototypes: &(impl Prototypes + ?Sized)) -> Self {
        let prototype = prototypes.prototype(template.kind);
        template.retain(|entry| has_effect(entry, prototype));
        Self { template }
    }

    #[must_use]
    pub fn kind(&self) -> Kind {
        self.template.kind
    }

    #[must_use]
    pub fn count(&self) -> Count {
        self.template.count
    }

    pub fn set_count(&mut self, count: Count) {
        self.template.count = count;
    }

    #[must_use]
    pub fn patch(&self) -> &[PatchEntry] {
        self.template.patch()
    }

    #[must_use]
    pub fn as_template(&self) -> &ItemTemplate {
        &self.template
    }

    #[must_use]
    pub fn into_template(self) -> ItemTemplate {
        self.template
    }

    #[must_use]
    pub fn set<T: ItemComponent>(
        mut self,
        value: T,
        prototypes: &(impl Prototypes + ?Sized),
    ) -> Self {
        let prototype = prototypes.prototype(self.kind());
        if prototype.and_then(Prototype::get::<T>) == Some(&value) {
            self.template.retain(|entry| !T::is_entry_of(entry));
        } else {
            self.template = self.template.set(value);
        }
        self
    }

    pub fn set_typed<'a, T: TypedWrite<'a>, L: NameLookup>(
        mut self,
        value: T,
        names: &L,
        prototypes: &(impl Prototypes + ?Sized),
    ) -> Result<Self, SavedError> {
        let mut bytes = Vec::new();
        SavedSeed::new(SHAPES, T::TYPE, names, &mut bytes)
            .ok_or(SavedError::UnknownComponentType)?
            .write(&value)
            .map_err(|_| SavedError::BadShapedValue(T::TYPE))?;
        let unchanged = prototypes
            .prototype(self.kind())
            .is_some_and(|prototype| prototype.opaque_same(T::TYPE, &bytes));
        self.template.retain(|entry| match entry {
            PatchEntry::UndecodedWire(value) => value.component() != T::TYPE,
            PatchEntry::UndecodedRemoval(removed) => *removed != T::TYPE,
            _ => true,
        });
        if !unchanged {
            self.template
                .put_entry(PatchEntry::UndecodedWire(UndecodedWireValue::new(
                    T::TYPE,
                    None,
                    bytes,
                )));
        }
        Ok(self)
    }

    #[must_use]
    pub fn unset<T: ItemComponent>(mut self, prototypes: &(impl Prototypes + ?Sized)) -> Self {
        let prototype = prototypes.prototype(self.kind());
        if prototype.and_then(Prototype::get::<T>).is_some() {
            self.template = self.template.unset::<T>();
        } else {
            self.template.retain(|entry| !T::is_entry_of(entry));
        }
        self
    }

    #[must_use]
    pub fn same_item(&self, other: &Self) -> bool {
        self.kind() == other.kind()
    }

    #[must_use]
    pub fn same_components(&self, other: &Self) -> bool {
        self.same_item(other)
            && self.patch().len() == other.patch().len()
            && self
                .patch()
                .iter()
                .zip(other.patch())
                .all(|(left, right)| same_entry(left, right))
    }

    #[must_use]
    pub fn exact(&self, other: &Self) -> bool {
        self.same_components(other) && self.count() == other.count()
    }

    #[must_use]
    pub fn exact_option(left: Option<&Self>, right: Option<&Self>) -> bool {
        match (left, right) {
            (Some(left), Some(right)) => left.exact(right),
            (None, None) => true,
            (Some(_), None) | (None, Some(_)) => false,
        }
    }
}

fn same_entry(left: &PatchEntry, right: &PatchEntry) -> bool {
    if left == right {
        return true;
    }
    let (PatchEntry::UndecodedWire(left), PatchEntry::UndecodedWire(right)) = (left, right) else {
        return false;
    };
    left.component() == right.component()
        && match (
            ValueRef::new(&SHAPES, left.component(), left.bytes()),
            ValueRef::new(&SHAPES, right.component(), right.bytes()),
        ) {
            (Some(left), Some(right)) => ValueView::same(left, right),
            _ => false,
        }
}

fn has_effect(entry: &PatchEntry, prototype: Option<&Prototype>) -> bool {
    match entry {
        PatchEntry::Value(value) => {
            prototype.and_then(|prototype| prototype.builtin(value.key())) != Some(value)
        }
        PatchEntry::Removal(key) => prototype.is_some_and(|prototype| prototype.contains(*key)),
        PatchEntry::UndecodedWire(value) => !prototype
            .is_some_and(|prototype| prototype.opaque_same(value.component(), value.bytes())),
        PatchEntry::UndecodedRemoval(component) => {
            prototype.is_some_and(|prototype| prototype.opaque_value(*component).is_some())
        }
        PatchEntry::Custom(_) | PatchEntry::Undecoded(_) => true,
    }
}
