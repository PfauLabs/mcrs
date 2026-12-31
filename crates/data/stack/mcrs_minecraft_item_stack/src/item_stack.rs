use crate::Count;
use crate::ItemTemplate;
use crate::Kind;
use crate::PatchEntry;
use mcrs_minecraft_item_shape::NameIds;
use mcrs_minecraft_item_shape::TypedWrite;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_nbt::{Budget, Compare, NetworkTag, same_value};

use crate::Prototype;
use crate::Prototypes;
use crate::SavedError;

#[derive(Clone, Debug)]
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

    pub fn set_typed<'a, T: TypedWrite<'a>, L: NameIds>(
        mut self,
        value: T,
        names: &L,
        prototypes: &(impl Prototypes + ?Sized),
    ) -> Result<Self, SavedError> {
        let prototype = prototypes.prototype(self.kind());
        self.template
            .patch_mut()
            .set_typed(&value, names, prototype)?;
        Ok(self)
    }

    #[must_use]
    pub fn same_item(&self, other: &Self) -> bool {
        self.kind() == other.kind()
    }

    #[must_use]
    pub fn same_components(&self, other: &Self, compare: &mut Compare) -> bool {
        self.same_item(other)
            && self.patch().len() == other.patch().len()
            && self
                .patch()
                .iter()
                .zip(other.patch())
                .all(|(left, right)| same_entry(left, right, compare))
    }
}

impl PartialEq for ItemStack {
    fn eq(&self, other: &Self) -> bool {
        self.count() == other.count()
            && self.same_item(other)
            && (self.patch() == other.patch()
                || self.same_components(other, &mut Compare::default()))
    }
}

fn same_entry(left: &PatchEntry, right: &PatchEntry, compare: &mut Compare) -> bool {
    if left == right {
        return true;
    }
    match (left, right) {
        (PatchEntry::Value(left), PatchEntry::Value(right)) => {
            left.component() == right.component()
                && match (
                    ValueRef::new(&SHAPES, left.component(), left.bytes()),
                    ValueRef::new(&SHAPES, right.component(), right.bytes()),
                ) {
                    (Some(left), Some(right)) => ValueView::same(left, right, compare),
                    _ => false,
                }
        }
        (PatchEntry::Unknown(left), PatchEntry::Unknown(right)) => {
            let read = |mut bytes| NetworkTag::read(&mut bytes, &mut Budget::unlimited());
            left.name == right.name
                && match (read(&left.bytes), read(&right.bytes)) {
                    (Ok(left), Ok(right)) => same_value(left.tag(), right.tag(), compare),
                    _ => false,
                }
        }
        _ => false,
    }
}

fn has_effect(entry: &PatchEntry, prototype: Option<&Prototype>) -> bool {
    match entry {
        PatchEntry::Value(value) => !prototype
            .is_some_and(|prototype| prototype.opaque_same(value.component(), value.bytes())),
        PatchEntry::Removal(component) => {
            prototype.is_some_and(|prototype| prototype.opaque_value(*component).is_some())
        }
        PatchEntry::Unknown(_) => true,
    }
}
