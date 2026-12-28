use alloc::boxed::Box;
use alloc::string::ToString;
use fixedbitset::FixedBitSet;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_shape::shapes::{
    ITEM_PREDICATE_COMPONENTS, ITEM_PREDICATE_COUNT, ITEM_PREDICATE_ITEMS,
    ITEM_PREDICATE_PREDICATES, ITEM_PREDICATE_ROOT, SHAPES,
};
use mcrs_minecraft_item_shape::{EntryKey, NameLookup, ValueRef, ValueView};
use mcrs_minecraft_item_shape_codec::ItemPredicateFile;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_value_provider::bounds::MinMaxBounds;

use crate::baked_component_predicate::BakedComponentPredicate;
use crate::component_holder::ComponentHolder;
use crate::item_predicate_issue::ItemPredicateIssue;
use crate::item_subject::ItemSubject;
use crate::saved_leaf::{id_bits, int_bounds, unreadable};

const UNREADABLE: ItemPredicateIssue = ItemPredicateIssue::UnreadableItemPredicate(None);

#[derive(Clone, Debug, PartialEq)]
pub struct BakedItemPredicate {
    items: Option<FixedBitSet>,
    count: MinMaxBounds<i32>,
    components: Box<[ExactComponent]>,
    predicates: Box<[BakedComponentPredicate]>,
}

impl BakedItemPredicate {
    pub fn read<L: NameLookup>(
        file: &ItemPredicateFile,
        names: &L,
        registries: &Registries,
    ) -> Result<Self, ItemPredicateIssue> {
        let bytes = file.bytes(names).map_err(|error| {
            ItemPredicateIssue::UnreadableItemPredicate(Some(error.to_string()))
        })?;
        let value = ValueRef::at_root(&SHAPES, ITEM_PREDICATE_ROOT, &bytes).ok_or(UNREADABLE)?;
        let ValueView::Record(record) = ValueView::of(value).map_err(unreadable)? else {
            return Err(UNREADABLE);
        };
        let field = |index: u8| record.field(index).map_err(unreadable);
        let items = ValueView::optional(field(ITEM_PREDICATE_ITEMS)?)
            .map_err(unreadable)?
            .map(|set| id_bits::<Item>(set, registries, ItemPredicateIssue::UnloadedItemTags))
            .transpose()?;
        let count = int_bounds(field(ITEM_PREDICATE_COUNT)?).map_err(unreadable)?;
        let ValueView::Entries(entries) =
            ValueView::of(field(ITEM_PREDICATE_COMPONENTS)?).map_err(unreadable)?
        else {
            return Err(UNREADABLE);
        };
        let components: Box<[ExactComponent]> = entries
            .map(|entry| {
                let (EntryKey::Component(component), value) = entry.map_err(unreadable)? else {
                    return Err(UNREADABLE);
                };
                Ok(ExactComponent {
                    component,
                    bytes: Box::from(value.bytes()),
                })
            })
            .collect::<Result<_, _>>()?;
        let ValueView::Entries(entries) =
            ValueView::of(field(ITEM_PREDICATE_PREDICATES)?).map_err(unreadable)?
        else {
            return Err(UNREADABLE);
        };
        let predicates: Box<[BakedComponentPredicate]> = entries
            .map(|entry| {
                let (key, value) = entry.map_err(unreadable)?;
                BakedComponentPredicate::read(key, value, registries)
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            items,
            count,
            components,
            predicates,
        })
    }

    #[must_use]
    pub fn matches(&self, subject: ItemSubject<'_>, table: &ItemTable) -> bool {
        match subject {
            ItemSubject::Stack { kind, count, patch } => self.test(
                kind.0,
                i32::from(count.get()),
                ComponentHolder::Stack(StackWithTable::from_parts(kind, count, patch, table)),
            ),
            ItemSubject::Empty => self.test(Item::Air.id().number(), 0, ComponentHolder::Empty),
        }
    }

    #[must_use]
    pub fn matches_count(&self, stack: &ItemStack, count: i32, table: &ItemTable) -> bool {
        self.test(
            stack.kind().0,
            count,
            ComponentHolder::Stack(StackWithTable::new(stack, table)),
        )
    }

    fn test(&self, item: u16, count: i32, holder: ComponentHolder<'_>) -> bool {
        self.items
            .as_ref()
            .is_none_or(|bits| bits.contains(usize::from(item)))
            && self.count.matches(count)
            && self
                .components
                .iter()
                .all(|component| component.matches(holder))
            && self
                .predicates
                .iter()
                .all(|predicate| predicate.matches(holder))
    }
}

#[derive(Clone, Debug, PartialEq)]
struct ExactComponent {
    component: ComponentType,
    bytes: Box<[u8]>,
}

impl ExactComponent {
    fn matches(&self, holder: ComponentHolder<'_>) -> bool {
        holder.has_equal_bytes(self.component, &self.bytes)
    }
}
