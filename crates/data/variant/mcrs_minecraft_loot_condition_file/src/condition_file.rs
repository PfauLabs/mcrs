use core::fmt;
use core::marker::PhantomData;
use core::num::NonZeroI64;

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use mcrs_minecraft_codec::NonEmpty;
use mcrs_minecraft_data_value::data_value;
use mcrs_minecraft_enchantment::level_based_value::{DispatchedLevelBasedValue, LevelBasedValue};
use mcrs_minecraft_environment_attribute::{
    AttributeType, AttributeValue, PlainValue, default_value, info,
};
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_item_shape_codec::{BlockPredicateFile, ItemPredicateFile};
use mcrs_minecraft_location_predicate::LocationPredicate;
use mcrs_minecraft_nbt_path::NbtPath;
use mcrs_minecraft_predicate::{DamageSourcePredicate, EntityPredicate};
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::de::{Error, MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::attribute_check::AttributeCheck;
use crate::entity_target::EntityTarget;
use crate::environment_read::{EnvironmentNumber, EnvironmentRead};
use crate::provider_form::{NumberValue, ProviderForm};

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(transparent)]
pub struct ConditionFile(pub Box<ConditionShape>);

impl mcrs_minecraft_resource::RegistryValue for ConditionFile {
    type Registry = mcrs_minecraft_loot::registry_keys::LootCondition;
}

mcrs_minecraft_registries::resolve_as_is!(ConditionFile);

#[data_value(text = Key)]
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "type")]
pub enum ConditionShape {
    #[serde(rename = "minecraft:inverted", alias = "inverted")]
    Inverted { term: ConditionFile },
    #[serde(rename = "minecraft:any_of", alias = "any_of")]
    AnyOf { terms: SetFile<ConditionFile> },
    #[serde(rename = "minecraft:all_of", alias = "all_of")]
    AllOf { terms: SetFile<ConditionFile> },
    #[serde(rename = "minecraft:random_chance", alias = "random_chance")]
    RandomChance { chance: FloatProviderFile },
    #[serde(
        rename = "minecraft:random_chance_with_enchanted_bonus",
        alias = "random_chance_with_enchanted_bonus"
    )]
    RandomChanceWithEnchantedBonus {
        enchantment: ResourceLocationBuf,
        #[serde(deserialize_with = "unit_interval")]
        unenchanted_chance: f32,
        #[serde(deserialize_with = "checked_level_based")]
        enchanted_chance: LevelBasedValue,
    },
    #[serde(rename = "minecraft:entity_properties", alias = "entity_properties")]
    EntityProperties {
        entity: EntityTarget,
        #[serde(skip_serializing_if = "Option::is_none")]
        predicate: Option<Box<EntityPredicate<Named>>>,
    },
    #[serde(rename = "minecraft:killed_by_player", alias = "killed_by_player")]
    KilledByPlayer,
    #[serde(rename = "minecraft:survives_explosion", alias = "survives_explosion")]
    SurvivesExplosion,
    #[serde(rename = "minecraft:entity_scores", alias = "entity_scores")]
    EntityScores {
        entity: EntityTarget,
        scores: KeyedFile<String, RangeFile<IntProviderFile>>,
    },
    #[serde(rename = "minecraft:match_block", alias = "match_block")]
    MatchBlock(BlockPredicateFile),
    #[serde(rename = "minecraft:match_tool", alias = "match_tool")]
    MatchTool {
        #[serde(skip_serializing_if = "Option::is_none")]
        predicate: Option<ItemPredicateFile>,
    },
    #[serde(rename = "minecraft:table_bonus", alias = "table_bonus")]
    TableBonus {
        enchantment: ResourceLocationBuf,
        chances: NonEmpty<f32>,
    },
    #[serde(
        rename = "minecraft:damage_source_properties",
        alias = "damage_source_properties"
    )]
    DamageSourceProperties {
        #[serde(skip_serializing_if = "Option::is_none")]
        predicate: Option<Box<DamageSourcePredicate<Named>>>,
    },
    #[serde(rename = "minecraft:location_check", alias = "location_check")]
    LocationCheck {
        #[serde(rename = "offsetX", skip_serializing_if = "zero_offset")]
        offset_x: Option<i32>,
        #[serde(rename = "offsetY", skip_serializing_if = "zero_offset")]
        offset_y: Option<i32>,
        #[serde(rename = "offsetZ", skip_serializing_if = "zero_offset")]
        offset_z: Option<i32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        predicate: Option<Box<LocationPredicate<Named>>>,
    },
    #[serde(rename = "minecraft:weather_check", alias = "weather_check")]
    WeatherCheck {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        raining: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        thundering: Option<bool>,
    },
    #[serde(rename = "minecraft:time_check", alias = "time_check")]
    TimeCheck {
        clock: ResourceLocationBuf,
        #[serde(skip_serializing_if = "Option::is_none")]
        period: Option<NonZeroI64>,
        value: RangeFile<IntProviderFile>,
    },
    #[serde(rename = "minecraft:int_value_check", alias = "int_value_check")]
    IntValueCheck {
        value: IntProviderFile,
        test: RangeFile<IntProviderFile>,
    },
    #[serde(rename = "minecraft:float_value_check", alias = "float_value_check")]
    FloatValueCheck {
        value: FloatProviderFile,
        test: RangeFile<FloatProviderFile>,
    },
    #[serde(
        rename = "minecraft:enchantment_active_check",
        alias = "enchantment_active_check"
    )]
    EnchantmentActiveCheck { active: bool },
    #[serde(
        rename = "minecraft:environment_attribute_check",
        alias = "environment_attribute_check"
    )]
    EnvironmentAttributeCheck(AttributeCheck),
    #[serde(untagged)]
    Key(ResourceLocationBuf),
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(transparent)]
pub struct IntProviderFile(pub ProviderForm<i32, TypedInt>);

impl mcrs_minecraft_resource::RegistryValue for IntProviderFile {
    type Registry = mcrs_minecraft_loot::registry_keys::ContextIntProvider;
}

mcrs_minecraft_registries::resolve_as_is!(IntProviderFile);

impl Serialize for IntProviderFile {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match &self.0 {
            ProviderForm::Constant(value) => value.serialize(serializer),
            ProviderForm::Key(key) => key.serialize(serializer),
            ProviderForm::Inline(typed) => match &**typed {
                TypedInt::Constant { value } => value.serialize(serializer),
                typed => typed.serialize(serializer),
            },
        }
    }
}

fn zero_int(provider: &Option<Int>) -> bool {
    provider.as_ref().is_none_or(|provider| match &provider.0 {
        ProviderForm::Constant(value) => *value == 0,
        ProviderForm::Key(_) => false,
        ProviderForm::Inline(typed) => {
            matches!(**typed, TypedInt::Constant { value } if value.0 == 0)
        }
    })
}

type Int = IntProviderFile;

#[data_value]
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "type")]
pub enum TypedInt {
    #[serde(rename = "minecraft:constant", alias = "constant")]
    Constant { value: NumberValue<i32> },
    #[serde(rename = "minecraft:abs", alias = "abs")]
    Abs { input: Int },
    #[serde(rename = "minecraft:negate", alias = "negate")]
    Negate { input: Int },
    #[serde(rename = "minecraft:from_float", alias = "from_float")]
    FromFloat { input: FloatProviderFile },
    #[serde(rename = "minecraft:sub", alias = "sub")]
    Sub { left: Int, right: Int },
    #[serde(rename = "minecraft:mod", alias = "mod")]
    Mod { left: Int, right: Int },
    #[serde(rename = "minecraft:floor_mod", alias = "floor_mod")]
    FloorMod { left: Int, right: Int },
    #[serde(rename = "minecraft:div", alias = "div")]
    Div { left: Int, right: Int },
    #[serde(rename = "minecraft:floor_div", alias = "floor_div")]
    FloorDiv { left: Int, right: Int },
    #[serde(rename = "minecraft:pow", alias = "pow")]
    Pow { base: Int, exponent: Int },
    #[serde(rename = "minecraft:uniform", alias = "uniform")]
    Uniform { min: Int, max: Int },
    #[serde(rename = "minecraft:add", alias = "add")]
    Add { inputs: SetFile<Int> },
    #[serde(rename = "minecraft:mul", alias = "mul")]
    Mul { inputs: SetFile<Int> },
    #[serde(rename = "minecraft:min", alias = "min")]
    Min { inputs: SetFile<Int> },
    #[serde(rename = "minecraft:max", alias = "max")]
    Max { inputs: SetFile<Int> },
    #[serde(rename = "minecraft:avg", alias = "avg")]
    Avg { inputs: SetFile<Int> },
    #[serde(rename = "minecraft:conditional", alias = "conditional")]
    Conditional {
        condition: ConditionFile,
        on_true: Int,
        #[serde(skip_serializing_if = "zero_int")]
        on_false: Option<Int>,
    },
    #[serde(rename = "minecraft:number_dispatcher", alias = "number_dispatcher")]
    NumberDispatcher {
        cases: Vec<DispatchCaseFile<Int>>,
        #[serde(skip_serializing_if = "zero_int")]
        default: Option<Int>,
    },
    #[serde(rename = "minecraft:weighted_list", alias = "weighted_list")]
    WeightedList { distribution: DistributionFile<Int> },
    #[serde(
        rename = "minecraft:environment_attribute",
        alias = "environment_attribute"
    )]
    EnvironmentAttribute {
        #[serde(deserialize_with = "int_environment")]
        attribute: EnvironmentRead<i32>,
    },
    #[serde(rename = "minecraft:storage", alias = "storage")]
    Storage {
        storage: ResourceLocationBuf,
        path: StoragePath,
        #[serde(skip_serializing_if = "zero_int")]
        fallback: Option<Int>,
    },
    #[serde(rename = "minecraft:binomial", alias = "binomial")]
    Binomial { n: Int, p: FloatProviderFile },
    #[serde(rename = "minecraft:score", alias = "score")]
    Score {
        target: ScoreTargetFile,
        score: String,
        #[serde(skip_serializing_if = "zero_int")]
        fallback: Option<Int>,
    },
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(transparent)]
pub struct FloatProviderFile(pub ProviderForm<f32, TypedFloat>);

impl mcrs_minecraft_resource::RegistryValue for FloatProviderFile {
    type Registry = mcrs_minecraft_loot::registry_keys::ContextFloatProvider;
}

mcrs_minecraft_registries::resolve_as_is!(FloatProviderFile);

impl Serialize for FloatProviderFile {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match &self.0 {
            ProviderForm::Constant(value) => value.serialize(serializer),
            ProviderForm::Key(key) => key.serialize(serializer),
            ProviderForm::Inline(typed) => match &**typed {
                TypedFloat::Constant { value } => value.serialize(serializer),
                typed => typed.serialize(serializer),
            },
        }
    }
}

fn zero_float(provider: &Option<Float>) -> bool {
    let zero = |value: f32| value.to_bits() == 0.0_f32.to_bits();
    provider.as_ref().is_none_or(|provider| match &provider.0 {
        ProviderForm::Constant(value) => zero(*value),
        ProviderForm::Key(_) => false,
        ProviderForm::Inline(typed) => {
            matches!(**typed, TypedFloat::Constant { value } if zero(value.0))
        }
    })
}

type Float = FloatProviderFile;

#[data_value]
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "type")]
pub enum TypedFloat {
    #[serde(rename = "minecraft:constant", alias = "constant")]
    Constant { value: NumberValue<f32> },
    #[serde(rename = "minecraft:abs", alias = "abs")]
    Abs { input: Float },
    #[serde(rename = "minecraft:negate", alias = "negate")]
    Negate { input: Float },
    #[serde(rename = "minecraft:floor", alias = "floor")]
    Floor { input: Float },
    #[serde(rename = "minecraft:ceil", alias = "ceil")]
    Ceil { input: Float },
    #[serde(rename = "minecraft:round", alias = "round")]
    Round { input: Float },
    #[serde(rename = "minecraft:truncate", alias = "truncate")]
    Truncate { input: Float },
    #[serde(rename = "minecraft:sqrt", alias = "sqrt")]
    Sqrt { input: Float },
    #[serde(rename = "minecraft:sin", alias = "sin")]
    Sin { input: Float },
    #[serde(rename = "minecraft:cos", alias = "cos")]
    Cos { input: Float },
    #[serde(rename = "minecraft:from_int", alias = "from_int")]
    FromInt { input: IntProviderFile },
    #[serde(rename = "minecraft:sub", alias = "sub")]
    Sub { left: Float, right: Float },
    #[serde(rename = "minecraft:mod", alias = "mod")]
    Mod { left: Float, right: Float },
    #[serde(rename = "minecraft:div", alias = "div")]
    Div { left: Float, right: Float },
    #[serde(rename = "minecraft:pow", alias = "pow")]
    Pow { base: Float, exponent: Float },
    #[serde(rename = "minecraft:uniform", alias = "uniform")]
    Uniform { min: Float, max: Float },
    #[serde(rename = "minecraft:add", alias = "add")]
    Add { inputs: SetFile<Float> },
    #[serde(rename = "minecraft:mul", alias = "mul")]
    Mul { inputs: SetFile<Float> },
    #[serde(rename = "minecraft:min", alias = "min")]
    Min { inputs: SetFile<Float> },
    #[serde(rename = "minecraft:max", alias = "max")]
    Max { inputs: SetFile<Float> },
    #[serde(rename = "minecraft:avg", alias = "avg")]
    Avg { inputs: SetFile<Float> },
    #[serde(rename = "minecraft:length", alias = "length")]
    Length { inputs: SetFile<Float> },
    #[serde(rename = "minecraft:conditional", alias = "conditional")]
    Conditional {
        condition: ConditionFile,
        on_true: Float,
        #[serde(skip_serializing_if = "zero_float")]
        on_false: Option<Float>,
    },
    #[serde(rename = "minecraft:number_dispatcher", alias = "number_dispatcher")]
    NumberDispatcher {
        cases: Vec<DispatchCaseFile<Float>>,
        #[serde(skip_serializing_if = "zero_float")]
        default: Option<Float>,
    },
    #[serde(rename = "minecraft:weighted_list", alias = "weighted_list")]
    WeightedList {
        distribution: DistributionFile<Float>,
    },
    #[serde(
        rename = "minecraft:environment_attribute",
        alias = "environment_attribute"
    )]
    EnvironmentAttribute {
        #[serde(deserialize_with = "float_environment")]
        attribute: EnvironmentRead<EnvironmentNumber>,
    },
    #[serde(rename = "minecraft:storage", alias = "storage")]
    Storage {
        storage: ResourceLocationBuf,
        path: StoragePath,
        #[serde(skip_serializing_if = "zero_float")]
        fallback: Option<Float>,
    },
    #[serde(rename = "minecraft:enchantment_level", alias = "enchantment_level")]
    EnchantmentLevel {
        #[serde(deserialize_with = "checked_level_based")]
        amount: LevelBasedValue,
    },
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct DispatchCaseFile<P> {
    pub condition: ConditionFile,
    pub value: P,
}

fn unit_interval<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    let chance = f32::deserialize(deserializer)?;
    if (0.0..=1.0).contains(&chance) {
        Ok(chance)
    } else {
        Err(D::Error::custom("a chance outside 0 to 1"))
    }
}

fn checked_level_based<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<LevelBasedValue, D::Error> {
    let value = LevelBasedValue::deserialize(deserializer)?;
    if well_formed(&value) {
        Ok(value)
    } else {
        Err(D::Error::custom("a clamped value with max <= min"))
    }
}

fn well_formed(value: &LevelBasedValue) -> bool {
    use DispatchedLevelBasedValue as V;
    match value {
        LevelBasedValue::Constant(_) => true,
        LevelBasedValue::Dispatched(dispatched) => match dispatched {
            V::Clamped { value, min, max } => max > min && well_formed(value),
            V::Fraction {
                numerator: first,
                denominator: second,
            }
            | V::Exponent {
                base: first,
                power: second,
            } => well_formed(first) && well_formed(second),
            V::Lookup { fallback, .. } => well_formed(fallback),
            V::LevelsSquared { .. } | V::Linear { .. } => true,
        },
    }
}

fn zero_offset(offset: &Option<i32>) -> bool {
    offset.is_none_or(|offset| offset == 0)
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoragePath {
    text: String,
    path: NbtPath,
}

impl StoragePath {
    pub fn parsed(&self) -> &NbtPath {
        &self.path
    }
}

impl<'de> Deserialize<'de> for StoragePath {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        let path = text.parse().map_err(D::Error::custom)?;
        Ok(Self { text, path })
    }
}

impl Serialize for StoragePath {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.text)
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(from = "RangeShape<P>", untagged)]
pub enum RangeFile<P> {
    Point(P),
    Bounds {
        #[serde(skip_serializing_if = "Option::is_none")]
        min: Option<P>,
        #[serde(skip_serializing_if = "Option::is_none")]
        max: Option<P>,
    },
}

#[data_value]
#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "a provider, or an object with optional `min` and `max`"
)]
enum RangeShape<P> {
    Bounds(BoundsShape<P>),
    Point(P),
}

#[derive(Deserialize)]
struct BoundsShape<P> {
    min: Option<P>,
    max: Option<P>,
    #[serde(rename = "type", default, deserialize_with = "provider_type")]
    provider_type: (),
}

impl<P> From<RangeShape<P>> for RangeFile<P> {
    fn from(shape: RangeShape<P>) -> Self {
        match shape {
            RangeShape::Bounds(BoundsShape {
                min,
                max,
                provider_type: (),
            }) => RangeFile::Bounds { min, max },
            RangeShape::Point(point) => RangeFile::Point(point),
        }
    }
}

fn provider_type<'de, D: Deserializer<'de>>(_: D) -> Result<(), D::Error> {
    Err(D::Error::custom("an object with `type` is a provider"))
}

#[derive(Debug, Clone, PartialEq)]
pub struct DistributionFile<P> {
    pub total: i32,
    pub entries: Vec<WeightedFile<P>>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct WeightedFile<P> {
    pub data: P,
    pub weight: i32,
}

impl<P: Serialize> Serialize for DistributionFile<P> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.entries.serialize(serializer)
    }
}

impl<'de, P: Deserialize<'de>> Deserialize<'de> for DistributionFile<P> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let entries = Vec::<WeightedFile<P>>::deserialize(deserializer)?;
        if entries.iter().any(|entry| entry.weight < 0) {
            return Err(D::Error::custom("a negative weight"));
        }
        let total: i64 = entries.iter().map(|entry| i64::from(entry.weight)).sum();
        let total = i32::try_from(total)
            .ok()
            .filter(|&total| total >= 1)
            .ok_or_else(|| D::Error::custom("the sum of the weights is outside 1..=2147483647"))?;
        Ok(Self { total, entries })
    }
}

#[data_value]
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum ScoreTargetFile {
    Bare(EntityTarget),
    Typed(TypedScoreTarget),
}

impl Serialize for ScoreTargetFile {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Bare(target) | Self::Typed(TypedScoreTarget::Context { target }) => {
                target.serialize(serializer)
            }
            Self::Typed(fixed) => fixed.serialize(serializer),
        }
    }
}

#[data_value]
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "type")]
pub enum TypedScoreTarget {
    #[serde(rename = "minecraft:fixed", alias = "fixed")]
    Fixed { name: String },
    #[serde(rename = "minecraft:context", alias = "context")]
    Context { target: EntityTarget },
}

#[data_value]
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum SetFile<T> {
    Tag(TagName),
    Many(Vec<T>),
    One(T),
}

impl<T: PartialEq> PartialEq for SetFile<T> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Tag(first), Self::Tag(second)) => first == second,
            (Self::Tag(_), _) | (_, Self::Tag(_)) => false,
            (first, second) => first.entries() == second.entries(),
        }
    }
}

impl<T> SetFile<T> {
    fn entries(&self) -> &[T] {
        match self {
            Self::Tag(_) => &[],
            Self::Many(many) => many,
            Self::One(one) => core::slice::from_ref(one),
        }
    }
}

impl<T: Serialize> Serialize for SetFile<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Tag(tag) => tag.serialize(serializer),
            Self::One(one) => one.serialize(serializer),
            Self::Many(many) => match many.as_slice() {
                [one] => one.serialize(serializer),
                many => many.serialize(serializer),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeyedFile<K, V>(pub Vec<KeyedEntry<K, V>>);

#[derive(Debug, Clone, PartialEq)]
pub struct KeyedEntry<K, V> {
    pub key: K,
    pub value: V,
}

impl<K, V> Default for KeyedFile<K, V> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<K: Serialize, V: Serialize> Serialize for KeyedFile<K, V> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for KeyedEntry { key, value } in &self.0 {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

struct Entries<K, V>(PhantomData<KeyedFile<K, V>>);

impl<'de, K: Deserialize<'de> + PartialEq, V: Deserialize<'de>> Visitor<'de> for Entries<K, V> {
    type Value = KeyedFile<K, V>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a map of keys to values")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<KeyedFile<K, V>, A::Error> {
        let mut entries: Vec<KeyedEntry<K, V>> = Vec::new();
        while let Some((key, value)) = map.next_entry::<K, V>()? {
            match entries.iter_mut().find(|entry| entry.key == key) {
                Some(entry) => entry.value = value,
                None => entries.push(KeyedEntry { key, value }),
            }
        }
        Ok(KeyedFile(entries))
    }
}

impl<'de, K: Deserialize<'de> + PartialEq, V: Deserialize<'de>> Deserialize<'de>
    for KeyedFile<K, V>
{
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(Entries(PhantomData))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct TagName(pub ResourceLocationBuf);

impl Serialize for TagName {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&format_args!("#{}", self.0))
    }
}

impl TryFrom<String> for TagName {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let Some(name) = text.strip_prefix('#') else {
            return Err(format!("{text} is not a tag"));
        };
        ResourceLocationBuf::read(name)
            .map(TagName)
            .map_err(|error| error.to_string())
    }
}

fn int_environment<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<EnvironmentRead<i32>, D::Error> {
    let attribute = EnvironmentAttribute::deserialize(deserializer)?;
    match (info(attribute).kind, default_value(attribute)) {
        (AttributeType::Integer, AttributeValue::Plain(PlainValue::Integer(default))) => {
            Ok(read(attribute, default))
        }
        _ => Err(not_a_number()),
    }
}

fn float_environment<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<EnvironmentRead<EnvironmentNumber>, D::Error> {
    let attribute = EnvironmentAttribute::deserialize(deserializer)?;
    let default = match (info(attribute).kind, default_value(attribute)) {
        (AttributeType::Integer, AttributeValue::Plain(PlainValue::Integer(default))) => {
            EnvironmentNumber::Int(default)
        }
        (
            AttributeType::Float | AttributeType::AngleDegrees,
            AttributeValue::Plain(PlainValue::Float(default)),
        ) => EnvironmentNumber::Float(default),
        _ => return Err(not_a_number()),
    };
    Ok(read(attribute, default))
}

fn read<T>(attribute: EnvironmentAttribute, default: T) -> EnvironmentRead<T> {
    EnvironmentRead {
        attribute,
        positional: info(attribute).positional,
        default,
    }
}

fn not_a_number<E: Error>() -> E {
    E::custom("the attribute value does not convert to the provider number")
}
