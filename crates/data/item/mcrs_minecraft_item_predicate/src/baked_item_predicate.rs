use alloc::boxed::Box;
use alloc::string::ToString;
use alloc::vec::Vec;
use fixedbitset::FixedBitSet;
use mcrs_minecraft_data_value::{DataValue, DataValueRef};
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_shape::shapes::{
    ITEM_PREDICATE_COUNT, ITEM_PREDICATE_ITEMS, ITEM_PREDICATE_PREDICATES, ITEM_PREDICATE_ROOT,
    SHAPES,
};
use mcrs_minecraft_item_shape::{NameLookup, ValueRef, ValueView};
use mcrs_minecraft_item_shape_codec::SavedSeed;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_saved::read_saved_bytes;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_value_provider::bounds::MinMaxBounds;
use serde::de::{DeserializeSeed, IntoDeserializer, value};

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
        saved: DataValueRef<'_>,
        names: &L,
        registries: &Registries,
    ) -> Result<Self, ItemPredicateIssue> {
        let mut bytes = Vec::new();
        let seed =
            SavedSeed::at_root(SHAPES, ITEM_PREDICATE_ROOT, names, &mut bytes).ok_or(UNREADABLE)?;
        saved
            .read::<DataValue, value::Error>()
            .and_then(|held| seed.deserialize(held.into_deserializer()))
            .map_err(|error| {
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
            components: exact_components(saved, names)?,
            predicates,
        })
    }

    #[must_use]
    pub fn matches(&self, subject: ItemSubject<'_>, table: &ItemTable) -> bool {
        match subject {
            ItemSubject::Stack(stack) => {
                self.matches_count(stack, i32::from(stack.count().get()), table)
            }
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

fn exact_components<L: NameLookup>(
    saved: DataValueRef<'_>,
    names: &L,
) -> Result<Box<[ExactComponent]>, ItemPredicateIssue> {
    let predicate = saved.get("components");
    let Some(components) = predicate.and_then(DataValueRef::entries) else {
        return Ok(Box::default());
    };
    components
        .map(|(name, component)| {
            let kind = DataComponentType::read(name).ok_or(UNREADABLE)?;
            let saved = component
                .read::<NbtTag, value::Error>()
                .map_err(|_| ItemPredicateIssue::UnreadableComponent)?;
            ExactComponent::bake_bytes(kind, &saved, names)
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
enum ExactComponent {
    Bytes {
        component: ComponentType,
        bytes: Box<[u8]>,
    },
    Unmodeled,
}

impl ExactComponent {
    fn bake_bytes<L: NameLookup>(
        kind: DataComponentType,
        saved: &NbtTag,
        names: &L,
    ) -> Result<Self, ItemPredicateIssue> {
        let component = ComponentType(kind.id().number());
        let mut bytes = Vec::new();
        match read_saved_bytes(component, saved, names, &mut bytes) {
            Ok(Some(_)) => Ok(Self::Bytes {
                component,
                bytes: bytes.into_boxed_slice(),
            }),
            Ok(None) => Ok(Self::Unmodeled),
            Err(_) => Err(ItemPredicateIssue::UnreadableComponent),
        }
    }

    fn matches(&self, holder: ComponentHolder<'_>) -> bool {
        match self {
            Self::Bytes { component, bytes } => holder.has_equal_bytes(*component, bytes),
            Self::Unmodeled => false,
        }
    }
}
