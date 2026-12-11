use std::fmt;

use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_block_key::block_keys::Block;
pub use mcrs_minecraft_block_predicate::state_properties::StatePropertiesPredicate;
use mcrs_minecraft_codec::unique_entries;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_entity_data_key::villager_type_keys::VillagerType;
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_potion::potion_keys::Potion;
use mcrs_minecraft_registries::{
    Named, Namer, Refs, Resolve, ResolveError, Resolved, Resolver, registry_value,
};
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use mcrs_minecraft_value_provider::bounds::MinMaxBounds;
use serde::de::{DeserializeSeed, Error as _, MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::component::common::{CompactList, EquipmentSlotGroup, NbtPredicate, serialize_entries};
use crate::component::fireworks::FireworkShape;
use crate::component::scalar::{named_record_codec, record_codec};
use crate::map_only::map_only;
use crate::patch::ComponentMap;
use crate::unit_map::deserialize_unit;
use crate::unit_map::serialize_unit;
use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;

use crate::Text;
use mcrs_minecraft_registries::Wire;
use mcrs_minecraft_wire::{Decode, Encode, Error, Result, VarInt, ensure, nested};
use std::io::Write;

pub const MAX_PARTIAL_PREDICATES: usize = 64;

macro_rules! predicate_newtype {
    ($($ty:ident($inner:ident<$mode:ty>)),* $(,)?) => {$(
        #[registry_value]
        #[derive(mcrs_minecraft_registries::FromWire)]
        #[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize, Encode, Decode)]
        #[serde(transparent)]
        pub struct $ty<M: Refs = Resolved>(pub $inner<$mode>);
    )*};
}

predicate_newtype!(
    CanPlaceOn(AdventureModePredicate<M>),
    CanBreak(AdventureModePredicate<M>),
    Lock(ItemPredicate<M::Nbt>),
);

mcrs_minecraft_registries::wire_as_named!(ItemPredicate);
mcrs_minecraft_registries::wire_as_named!(ComponentPredicates);

macro_rules! empty_default {
    ($($ty:ident { $($field:ident: $value:expr),* $(,)? }),* $(,)?) => {$(
        impl<M: Refs> Default for $ty<M> {
            fn default() -> Self {
                $ty { $($field: $value),* }
            }
        }
    )*};
}

#[registry_value]
#[derive(
    mcrs_minecraft_registries::FromWire, Clone, Debug, PartialEq, Serialize, Encode, Decode,
)]
#[serde(transparent)]
pub struct AdventureModePredicate<M: Refs = Resolved>(pub CompactList<BlockPredicate<M>>);

impl<M: Refs> Default for AdventureModePredicate<M> {
    fn default() -> Self {
        AdventureModePredicate(CompactList(vec![BlockPredicate::default()]))
    }
}

impl<'de> Deserialize<'de> for AdventureModePredicate<Named> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let predicates = CompactList::<BlockPredicate<Named>>::deserialize(d)?;
        if predicates.0.is_empty() {
            return Err(D::Error::custom("List must have contents"));
        }
        Ok(AdventureModePredicate(predicates))
    }
}

#[derive(
    Clone, Debug, PartialEq, mcrs_minecraft_registries::Resolve, mcrs_minecraft_registries::FromWire,
)]
pub struct BlockPredicate<M: Refs = Resolved> {
    pub blocks: Option<M::Set<Block>>,
    pub state: Option<StatePropertiesPredicate>,
    pub nbt: Option<NbtPredicate>,
    pub matchers: DataComponentMatchers<M>,
}

empty_default! {
    BlockPredicate {
        blocks: None,
        state: None,
        nbt: None,
        matchers: DataComponentMatchers::default(),
    },
}

impl Serialize for BlockPredicate<Named> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(None)?;
        if let Some(blocks) = &self.blocks {
            map.serialize_entry("blocks", blocks)?;
        }
        if let Some(state) = &self.state {
            map.serialize_entry("state", state)?;
        }
        if let Some(nbt) = &self.nbt {
            map.serialize_entry("nbt", nbt)?;
        }
        self.matchers.serialize_entries(&mut map)?;
        map.end()
    }
}

impl<'de> Deserialize<'de> for BlockPredicate<Named> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Repr {
            #[serde(default)]
            blocks: Option<<Named as Refs>::Set<Block>>,
            #[serde(default)]
            state: Option<StatePropertiesPredicate>,
            #[serde(default)]
            nbt: Option<NbtPredicate>,
            #[serde(default)]
            components: Option<ComponentMap<Named>>,
            #[serde(default)]
            predicates: Option<ComponentPredicates<Named>>,
        }

        let repr: Repr = map_only(d)?;
        Ok(BlockPredicate {
            blocks: repr.blocks,
            state: repr.state,
            nbt: repr.nbt,
            matchers: DataComponentMatchers {
                components: repr.components.unwrap_or_default(),
                predicates: repr.predicates.unwrap_or_default(),
            },
        })
    }
}

#[derive(Clone, Debug, PartialEq, mcrs_minecraft_registries::Resolve)]
pub struct ItemPredicate<M: Refs = Resolved> {
    pub items: Option<M::Set<Item>>,
    pub count: MinMaxBounds<i32>,
    pub matchers: DataComponentMatchers<M>,
}

empty_default! {
    ItemPredicate {
        items: None,
        count: MinMaxBounds::ANY,
        matchers: DataComponentMatchers::default(),
    },
}

impl Serialize for ItemPredicate<Named> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(None)?;
        if let Some(items) = &self.items {
            map.serialize_entry("items", items)?;
        }
        if !self.count.is_any() {
            map.serialize_entry("count", &self.count)?;
        }
        self.matchers.serialize_entries(&mut map)?;
        map.end()
    }
}

impl<'de> Deserialize<'de> for ItemPredicate<Named> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Repr {
            #[serde(default)]
            items: Option<<Named as Refs>::Set<Item>>,
            #[serde(default)]
            count: Option<MinMaxBounds<i32>>,
            #[serde(default)]
            components: Option<ComponentMap<Named>>,
            #[serde(default)]
            predicates: Option<ComponentPredicates<Named>>,
        }

        let repr: Repr = map_only(d)?;
        Ok(ItemPredicate {
            items: repr.items,
            count: repr.count.unwrap_or(MinMaxBounds::ANY),
            matchers: DataComponentMatchers {
                components: repr.components.unwrap_or_default(),
                predicates: repr.predicates.unwrap_or_default(),
            },
        })
    }
}

#[derive(
    Clone, Debug, PartialEq, mcrs_minecraft_registries::Resolve, mcrs_minecraft_registries::FromWire,
)]
pub struct DataComponentMatchers<M: Refs = Resolved> {
    pub components: ComponentMap<M>,
    pub predicates: ComponentPredicates<M::Nbt>,
}

empty_default! {
    DataComponentMatchers {
        components: ComponentMap::default(),
        predicates: ComponentPredicates::default(),
    },
}

impl<M: Refs> DataComponentMatchers<M> {
    pub fn is_empty(&self) -> bool {
        self.components.0.is_empty() && self.predicates.0.is_empty()
    }
}

impl DataComponentMatchers<Named> {
    fn serialize_entries<S: SerializeMap>(&self, map: &mut S) -> Result<(), S::Error> {
        if !self.components.0.is_empty() {
            map.serialize_entry("components", &self.components)?;
        }
        if !self.predicates.0.is_empty() {
            map.serialize_entry("predicates", &self.predicates)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, mcrs_minecraft_registries::Resolve)]
pub struct ComponentPredicates<M: Refs = Resolved>(pub Vec<ComponentPredicateEntry<M>>);

impl<M: Refs> Default for ComponentPredicates<M> {
    fn default() -> Self {
        ComponentPredicates(Vec::new())
    }
}

impl<M: Refs> PartialEq for ComponentPredicates<M> {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len() && self.0.iter().all(|entry| other.0.contains(entry))
    }
}

#[derive(Clone, Debug, PartialEq, mcrs_minecraft_registries::Resolve)]
pub enum ComponentPredicateEntry<M: Refs = Resolved> {
    Typed(ComponentPredicate<M>),
    AnyValue(DataComponentType),
}

impl<M: Refs> ComponentPredicateEntry<M> {
    pub fn same_key(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Typed(a), Self::Typed(b)) => a.kind() == b.kind(),
            (Self::AnyValue(a), Self::AnyValue(b)) => a == b,
            _ => false,
        }
    }

    fn id(&self) -> ResourceLocation<'static> {
        match self {
            Self::Typed(predicate) => predicate.kind().location(),
            Self::AnyValue(kind) => kind.location(),
        }
    }
}

impl Serialize for ComponentPredicates<Named> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(self.0.len()))?;
        for entry in &self.0 {
            match entry {
                ComponentPredicateEntry::Typed(predicate) => {
                    map.serialize_entry(&entry.id(), predicate)?;
                }
                ComponentPredicateEntry::AnyValue(_) => {
                    map.serialize_entry(&entry.id(), &UnitMap)?;
                }
            }
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for ComponentPredicates<Named> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct PredicatesVisitor;

        impl<'de> Visitor<'de> for PredicatesVisitor {
            type Value = ComponentPredicates<Named>;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a map of predicate or component ids to predicates")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut entries: Vec<ComponentPredicateEntry<Named>> = Vec::new();
                while let Some(key) = map.next_key::<String>()? {
                    let entry = match DataComponentPredicateType::read(&key) {
                        Some(kind) => ComponentPredicateEntry::Typed(
                            map.next_value_seed(ComponentPredicateSeed(kind))?,
                        ),
                        None => match DataComponentType::read(&key) {
                            Some(kind) => {
                                map.next_value::<UnitMap>()?;
                                ComponentPredicateEntry::AnyValue(kind)
                            }
                            None => {
                                return Err(A::Error::custom(format_args!(
                                    "Unknown registry key in ResourceKey[minecraft:root / minecraft:data_component_predicate_type]: {key}"
                                )));
                            }
                        },
                    };
                    if entries.iter().any(|seen| seen.same_key(&entry)) {
                        return Err(A::Error::custom(format_args!("Duplicate key '{key}'")));
                    }
                    entries.push(entry);
                }
                Ok(ComponentPredicates(entries))
            }
        }

        d.deserialize_map(PredicatesVisitor)
    }
}

pub struct UnitMap;

impl Serialize for UnitMap {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        serialize_unit(s)
    }
}

impl<'de> Deserialize<'de> for UnitMap {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        deserialize_unit(d).map(|()| UnitMap)
    }
}

pub struct ComponentPredicateSeed(pub DataComponentPredicateType);

macro_rules! predicate_types {
    ($($variant:ident($ty:ty)),* $(,)?) => {
        #[derive(Clone, Debug, PartialEq, mcrs_minecraft_registries::Resolve)]
        pub enum ComponentPredicate<M: Refs = Resolved> {
            $($variant($ty)),*
        }

        impl<M: Refs> ComponentPredicate<M> {
            pub fn kind(&self) -> DataComponentPredicateType {
                match self {
                    $(Self::$variant(_) => DataComponentPredicateType::$variant),*
                }
            }
        }

        impl<M: Refs> Serialize for ComponentPredicate<M>
        where
            $($ty: Serialize),*
        {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                match self {
                    $(Self::$variant(value) => value.serialize(s)),*
                }
            }
        }

        fn read_predicate<'de, M: Refs, D: Deserializer<'de>>(
            kind: DataComponentPredicateType,
            d: D,
        ) -> Result<ComponentPredicate<M>, D::Error>
        where
            $($ty: Deserialize<'de>),*
        {
            match kind {
                $(DataComponentPredicateType::$variant => <$ty as Deserialize<'de>>::deserialize(d).map(ComponentPredicate::$variant)),*
            }
        }

        impl<'de> DeserializeSeed<'de> for ComponentPredicateSeed {
            type Value = ComponentPredicate<Named>;

            fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
                read_predicate::<Named, D>(self.0, d)
            }
        }
    };
}

predicate_types! {
    Damage(DamagePredicate),
    Enchantments(EnchantmentsPredicate<M>),
    StoredEnchantments(EnchantmentsPredicate<M>),
    PotionContents(PotionsPredicate<M>),
    CustomData(NbtPredicate),
    Container(ContainerPredicate<M>),
    BundleContents(ContainerPredicate<M>),
    FireworkExplosion(FireworkPredicate),
    Fireworks(FireworksPredicate),
    WritableBookContent(WritableBookPredicate),
    WrittenBookContent(WrittenBookPredicate<M>),
    AttributeModifiers(AttributeModifiersPredicate<M>),
    Trim(TrimPredicate<M>),
    JukeboxPlayable(JukeboxPlayablePredicate<M>),
    VillagerVariant(M::Set<VillagerType>),
}

record_codec! {
    DamagePredicate,
    MobEffectInstancePredicate,
    CollectionPredicate<P>,
    CountedPredicate<P>,
    FireworkPredicate,
    FireworksPredicate,
    WritableBookPredicate,
}

named_record_codec! {
    EnchantmentPredicate,
    PotionsPredicate,
    ContainerPredicate,
    WrittenBookPredicate,
    AttributeModifiersPredicate,
    AttributeModifierPredicate,
    TrimPredicate,
    JukeboxPlayablePredicate,
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct DamagePredicate {
    #[serde(default, skip_serializing_if = "MinMaxBounds::is_any")]
    pub durability: MinMaxBounds<i32>,
    #[serde(default, skip_serializing_if = "MinMaxBounds::is_any")]
    pub damage: MinMaxBounds<i32>,
}

#[registry_value]
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EnchantmentsPredicate<M: Refs = Resolved>(pub Vec<EnchantmentPredicate<M>>);

#[registry_value]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct EnchantmentPredicate<M: Refs = Resolved> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enchantments: Option<M::Set<Enchantment>>,
    #[serde(default, skip_serializing_if = "MinMaxBounds::is_any")]
    pub levels: MinMaxBounds<i32>,
}

#[registry_value]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct PotionsPredicate<M: Refs = Resolved> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub potions: Option<M::Set<Potion>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effects: Option<CollectionPredicate<MobEffectsPredicate<M>>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MobEffectsPredicate<M: Refs = Resolved>(
    pub Vec<(M::Id<MobEffect>, MobEffectInstancePredicate)>,
);

impl<M: Refs> Default for MobEffectsPredicate<M> {
    fn default() -> Self {
        MobEffectsPredicate(Vec::new())
    }
}

impl Resolve for MobEffectsPredicate {
    type Named = MobEffectsPredicate<Named>;

    fn resolve<C: Resolver>(named: Self::Named, ctx: &C) -> Result<Self, ResolveError> {
        named
            .0
            .into_iter()
            .map(|(key, predicate)| Ok((Resolve::resolve(key, ctx)?, predicate)))
            .collect::<Result<_, _>>()
            .map(MobEffectsPredicate)
    }

    fn name<C: Namer>(&self, names: &C) -> Result<Self::Named, ResolveError> {
        self.0
            .iter()
            .map(|(id, predicate)| Ok((id.name(names)?, predicate.clone())))
            .collect::<Result<_, _>>()
            .map(MobEffectsPredicate)
    }
}

impl Serialize for MobEffectsPredicate<Named> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        serialize_entries(&self.0, s)
    }
}

impl<'de> Deserialize<'de> for MobEffectsPredicate<Named> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        unique_entries(d).map(MobEffectsPredicate)
    }
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct MobEffectInstancePredicate {
    #[serde(default, skip_serializing_if = "MinMaxBounds::is_any")]
    pub amplifier: MinMaxBounds<i32>,
    #[serde(default, skip_serializing_if = "MinMaxBounds::is_any")]
    pub duration: MinMaxBounds<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ambient: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    remote = "Self",
    bound(serialize = "P: Serialize", deserialize = "P: Deserialize<'de>")
)]
pub struct CollectionPredicate<P> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contains: Option<Vec<P>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<Vec<CountedPredicate<P>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<MinMaxBounds<i32>>,
}

impl<P> Default for CollectionPredicate<P> {
    fn default() -> Self {
        CollectionPredicate {
            contains: None,
            count: None,
            size: None,
        }
    }
}

impl<P: Resolve> Resolve for CollectionPredicate<P> {
    type Named = CollectionPredicate<P::Named>;

    fn resolve<C: Resolver>(named: Self::Named, ctx: &C) -> Result<Self, ResolveError> {
        Ok(CollectionPredicate {
            contains: Option::resolve(named.contains, ctx).map_err(|e| e.at("contains"))?,
            count: Option::resolve(named.count, ctx).map_err(|e| e.at("count"))?,
            size: named.size,
        })
    }

    fn name<C: Namer>(&self, names: &C) -> Result<Self::Named, ResolveError> {
        Ok(CollectionPredicate {
            contains: self.contains.name(names).map_err(|e| e.at("contains"))?,
            count: self.count.name(names).map_err(|e| e.at("count"))?,
            size: self.size,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    remote = "Self",
    bound(serialize = "P: Serialize", deserialize = "P: Deserialize<'de>")
)]
pub struct CountedPredicate<P> {
    pub test: P,
    pub count: MinMaxBounds<i32>,
}

impl<P: Resolve> Resolve for CountedPredicate<P> {
    type Named = CountedPredicate<P::Named>;

    fn resolve<C: Resolver>(named: Self::Named, ctx: &C) -> Result<Self, ResolveError> {
        Ok(CountedPredicate {
            test: P::resolve(named.test, ctx).map_err(|e| e.at("test"))?,
            count: named.count,
        })
    }

    fn name<C: Namer>(&self, names: &C) -> Result<Self::Named, ResolveError> {
        Ok(CountedPredicate {
            test: self.test.name(names).map_err(|e| e.at("test"))?,
            count: self.count,
        })
    }
}

#[registry_value]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct ContainerPredicate<M: Refs = Resolved> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<CollectionPredicate<ItemPredicate<M>>>,
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct FireworkPredicate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<FireworkShape>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_twinkle: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_trail: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct FireworksPredicate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explosions: Option<CollectionPredicate<FireworkPredicate>>,
    #[serde(default, skip_serializing_if = "MinMaxBounds::is_any")]
    pub flight_duration: MinMaxBounds<i32>,
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct WritableBookPredicate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pages: Option<CollectionPredicate<String>>,
}

#[registry_value]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct WrittenBookPredicate<M: Refs = Resolved> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pages: Option<CollectionPredicate<Text<M>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "MinMaxBounds::is_any")]
    pub generation: MinMaxBounds<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved: Option<bool>,
}

#[registry_value]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct AttributeModifiersPredicate<M: Refs = Resolved> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modifiers: Option<CollectionPredicate<AttributeModifierPredicate<M>>>,
}

#[registry_value]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct AttributeModifierPredicate<M: Refs = Resolved> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribute: Option<M::Set<Attribute>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<ResourceLocationBuf>,
    #[serde(default, skip_serializing_if = "MinMaxBounds::is_any")]
    pub amount: MinMaxBounds<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<ModifierOperation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<EquipmentSlotGroup>,
}

#[registry_value]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct TrimPredicate<M: Refs = Resolved> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<M::Set<mcrs_minecraft_item_component_key::registry_keys::TrimMaterial>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<M::Set<mcrs_minecraft_item_component_key::registry_keys::TrimPattern>>,
}

#[registry_value]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self")]
pub struct JukeboxPlayablePredicate<M: Refs = Resolved> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub song: Option<M::Set<mcrs_minecraft_item_component_key::registry_keys::JukeboxSong>>,
}

empty_default! {
    EnchantmentPredicate { enchantments: None, levels: MinMaxBounds::ANY },
    PotionsPredicate { potions: None, effects: None },
    ContainerPredicate { items: None },
    WrittenBookPredicate {
        pages: None,
        author: None,
        title: None,
        generation: MinMaxBounds::ANY,
        resolved: None,
    },
    AttributeModifiersPredicate { modifiers: None },
    AttributeModifierPredicate {
        attribute: None,
        id: None,
        amount: MinMaxBounds::ANY,
        operation: None,
        slot: None,
    },
    TrimPredicate { material: None, pattern: None },
    JukeboxPlayablePredicate { song: None },
}

impl Encode for BlockPredicate<Wire> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.blocks.encode(&mut w)?;
        self.state.encode(&mut w)?;
        self.nbt.encode(&mut w)?;
        self.matchers.encode(w)
    }
}

impl Decode<'_> for BlockPredicate<Wire> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        nested(|| {
            Ok(BlockPredicate {
                blocks: Option::decode(r)?,
                state: Option::decode(r)?,
                nbt: Option::decode(r)?,
                matchers: DataComponentMatchers::decode(r)?,
            })
        })
    }
}

impl Encode for DataComponentMatchers<Wire> {
    fn encode(&self, mut w: impl Write) -> Result<()> {
        let w: &mut dyn Write = &mut w;
        self.components.encode(&mut *w)?;
        let predicates = &self.predicates.0;
        ensure!(
            predicates.len() <= MAX_PARTIAL_PREDICATES,
            "list of {} entries exceeds the maximum of {MAX_PARTIAL_PREDICATES}",
            predicates.len()
        );
        VarInt(predicates.len() as i32).encode(&mut *w)?;
        for entry in predicates {
            match entry {
                ComponentPredicateEntry::Typed(predicate) => {
                    true.encode(&mut *w)?;
                    predicate.kind().encode(&mut *w)?;
                    mcrs_minecraft_nbt_serde::encode_wire(predicate, &mut *w)?;
                }
                ComponentPredicateEntry::AnyValue(kind) => {
                    false.encode(&mut *w)?;
                    kind.encode(&mut *w)?;
                    mcrs_minecraft_nbt_serde::encode_wire(&UnitMap, &mut *w)?;
                }
            }
        }
        Ok(())
    }
}

impl Decode<'_> for DataComponentMatchers<Wire> {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        let components = ComponentMap::decode(r)?;
        let partial = VarInt::decode(r)?.0;
        ensure!(
            (0..=MAX_PARTIAL_PREDICATES as i32).contains(&partial),
            "list of {partial} entries exceeds the maximum of {MAX_PARTIAL_PREDICATES}"
        );
        let mut predicates = ComponentPredicates::default();
        for _ in 0..partial {
            let entry = if bool::decode(r)? {
                let kind = DataComponentPredicateType::decode(r)?;
                ComponentPredicateEntry::Typed(decode_predicate_wire(kind, r)?)
            } else {
                let kind = DataComponentType::decode(r)?;
                mcrs_minecraft_nbt_serde::decode_wire::<UnitMap>(r)?;
                ComponentPredicateEntry::AnyValue(kind)
            };
            ensure!(
                !predicates.0.iter().any(|seen| seen.same_key(&entry)),
                "duplicate data component predicate"
            );
            predicates.0.push(entry);
        }
        Ok(DataComponentMatchers {
            components,
            predicates,
        })
    }
}

fn decode_predicate_wire(
    kind: DataComponentPredicateType,
    r: &mut &[u8],
) -> Result<ComponentPredicate<Named>> {
    mcrs_minecraft_nbt_serde::read_wire(r, |d| {
        ComponentPredicateSeed(kind)
            .deserialize(&mut *d)
            .map_err(Error::other)
    })
}
