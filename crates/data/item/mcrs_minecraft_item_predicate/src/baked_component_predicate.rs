use alloc::boxed::Box;
use alloc::string::ToString;
use alloc::vec::Vec;
use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_equipment::AttributeModifiers;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape::{EntryKey, Holds, NameLookup, RootId, ValueRef, ValueView};
use mcrs_minecraft_item_shape_codec::SavedSeed;
use mcrs_minecraft_item_stack::Damage;
use mcrs_minecraft_item_stack::MaxDamage;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt_serde::tag_deserializer::TagDeserializer;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_value_provider::bounds::MinMaxBounds;
use mcrs_minecraft_wire::Decode;
use serde::de::DeserializeSeed;

use crate::baked_collection::BakedCollection;
use crate::baked_enchantment_predicate::BakedEnchantmentPredicate;
use crate::baked_modifier_predicate::BakedModifierPredicate;
use crate::component_holder::ComponentHolder;
use crate::item_predicate_issue::ItemPredicateIssue;
use crate::saved_leaf::{int_bounds, unreadable};

const UNREADABLE: ItemPredicateIssue = ItemPredicateIssue::UnreadableItemPredicate(None);
const DAMAGE_DURABILITY: u8 = 0;
const DAMAGE_DAMAGE: u8 = 1;
const ATTRIBUTE_MODIFIERS_MODIFIERS: u8 = 0;

#[derive(Clone, Debug, PartialEq)]
pub struct BakedComponentPredicate(ComponentTest);

#[derive(Clone, Debug, PartialEq)]
enum ComponentTest {
    Present(DataComponentType),
    Damage(DamageTest),
    Enchantments(Box<[BakedEnchantmentPredicate]>),
    AttributeModifiers(Option<BakedCollection<BakedModifierPredicate>>),
    Always,
    Never,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct DamageTest {
    durability: MinMaxBounds<i32>,
    damage: MinMaxBounds<i32>,
}

impl BakedComponentPredicate {
    #[must_use]
    pub fn present(kind: DataComponentType) -> Self {
        Self(ComponentTest::Present(kind))
    }

    pub fn bake<L: NameLookup>(
        kind: DataComponentPredicateType,
        saved: &NbtTag,
        names: &L,
        registries: &Registries,
    ) -> Result<Self, ItemPredicateIssue> {
        let root = RootId::Predicate(kind.id().number());
        let mut bytes = Vec::new();
        SavedSeed::at_root(SHAPES, root, names, &mut bytes)
            .ok_or(UNREADABLE)?
            .deserialize(TagDeserializer(saved))
            .map_err(|error| {
                ItemPredicateIssue::UnreadableItemPredicate(Some(error.to_string()))
            })?;
        let value = ValueRef::at_root(&SHAPES, root, &bytes).ok_or(UNREADABLE)?;
        ComponentTest::read(kind, value, registries).map(Self)
    }

    pub(crate) fn read(
        key: EntryKey<'_>,
        value: ValueRef<'_>,
        registries: &Registries,
    ) -> Result<Self, ItemPredicateIssue> {
        let id = match key {
            EntryKey::Component(component) => {
                return DataComponentType::ALL
                    .get(usize::from(component.0))
                    .map(|kind| Self::present(*kind))
                    .ok_or(UNREADABLE);
            }
            EntryKey::Predicate(id) => id,
            EntryKey::Value(_) => return Err(UNREADABLE),
        };
        let kind = DataComponentPredicateType::ALL
            .get(usize::from(id))
            .ok_or(UNREADABLE)?;
        ComponentTest::read(*kind, value, registries).map(Self)
    }

    #[must_use]
    pub fn matches_stack(&self, stack: StackWithTable<'_, ItemTable>) -> bool {
        self.matches(ComponentHolder::Stack(stack))
    }

    pub(crate) fn matches(&self, holder: ComponentHolder<'_>) -> bool {
        self.0.matches(holder)
    }
}

impl ComponentTest {
    fn read(
        kind: DataComponentPredicateType,
        value: ValueRef<'_>,
        registries: &Registries,
    ) -> Result<Self, ItemPredicateIssue> {
        Ok(match kind {
            DataComponentPredicateType::Damage => {
                let ValueView::Record(record) = ValueView::of(value).map_err(unreadable)? else {
                    return Err(UNREADABLE);
                };
                let bounds =
                    |index: u8| record.field(index).and_then(int_bounds).map_err(unreadable);
                Self::Damage(DamageTest {
                    durability: bounds(DAMAGE_DURABILITY)?,
                    damage: bounds(DAMAGE_DAMAGE)?,
                })
            }
            DataComponentPredicateType::Enchantments => {
                let ValueView::Elements(elements) = ValueView::of(value).map_err(unreadable)?
                else {
                    return Err(UNREADABLE);
                };
                Self::Enchantments(
                    elements
                        .map(|element| {
                            BakedEnchantmentPredicate::read(
                                element.map_err(unreadable)?,
                                registries,
                            )
                        })
                        .collect::<Result<_, _>>()?,
                )
            }
            DataComponentPredicateType::AttributeModifiers => {
                let ValueView::Record(record) = ValueView::of(value).map_err(unreadable)? else {
                    return Err(UNREADABLE);
                };
                let modifiers = record
                    .field(ATTRIBUTE_MODIFIERS_MODIFIERS)
                    .and_then(ValueView::optional)
                    .map_err(unreadable)?;
                Self::AttributeModifiers(
                    modifiers
                        .map(|modifiers| {
                            BakedCollection::read(modifiers, |element| {
                                BakedModifierPredicate::read(element, registries)
                            })
                        })
                        .transpose()?,
                )
            }
            DataComponentPredicateType::CustomData => {
                let ValueView::Nbt(mut bytes) = ValueView::of(value).map_err(unreadable)? else {
                    return Err(UNREADABLE);
                };
                let expected = NbtCompound::decode(&mut bytes).map_err(|_| UNREADABLE)?;
                if expected.child_tags.is_empty() {
                    Self::Always
                } else {
                    Self::Never
                }
            }
            DataComponentPredicateType::StoredEnchantments
            | DataComponentPredicateType::PotionContents
            | DataComponentPredicateType::Container
            | DataComponentPredicateType::BundleContents
            | DataComponentPredicateType::FireworkExplosion
            | DataComponentPredicateType::Fireworks
            | DataComponentPredicateType::WritableBookContent
            | DataComponentPredicateType::WrittenBookContent
            | DataComponentPredicateType::Trim
            | DataComponentPredicateType::JukeboxPlayable
            | DataComponentPredicateType::VillagerVariant => Self::Never,
        })
    }

    fn matches(&self, holder: ComponentHolder<'_>) -> bool {
        match self {
            Self::Present(kind) => holder.has(*kind),
            Self::Damage(predicate) => {
                let damage: Option<Damage> = Holds::get(&holder);
                damage.is_some_and(|damage| {
                    let max: Option<MaxDamage> = Holds::get(&holder);
                    let durability = i64::from(max.map_or(0, |max| max.0)) - i64::from(damage.0);
                    let bounds = MinMaxBounds {
                        min: predicate.durability.min.map(i64::from),
                        max: predicate.durability.max.map(i64::from),
                    };
                    bounds.matches(durability) && predicate.damage.matches(damage.0)
                })
            }
            Self::Enchantments(elements) => {
                let held: Option<Enchantments<'_>> = Holds::get(&holder);
                held.is_some_and(|component| {
                    elements.iter().all(|element| element.matches(&component))
                })
            }
            Self::AttributeModifiers(modifiers) => {
                let held: Option<AttributeModifiers<'_>> = Holds::get(&holder);
                held.is_some_and(|component| {
                    modifiers.as_ref().is_none_or(|collection| {
                        collection.matches(component.iter(), BakedModifierPredicate::matches)
                    })
                })
            }
            Self::Always => true,
            Self::Never => false,
        }
    }
}
