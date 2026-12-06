use core::num::NonZeroI64;

use mcrs_minecraft_enchantment::level_based_value::LevelBasedValue;
use mcrs_minecraft_item::component::predicate::{BlockPredicate, ItemPredicate};
use mcrs_minecraft_loot::registry_keys::LootCondition;
use mcrs_minecraft_nbt_path::NbtPath;
use mcrs_minecraft_predicate::{DamageSourcePredicate, EntityPredicate, LocationPredicate};
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_resource::{ResourceLocationBuf, TagKeyBuf};
use serde::de::Error;
use serde::{Deserialize, Deserializer};

use crate::attribute_check::AttributeCheck;
use crate::distribution_file::DistributionFile;
use crate::entity_target::EntityTarget;
use crate::environment_read::{
    EnvironmentNumber, EnvironmentRead, float_environment, int_environment,
};
use crate::level_based::checked_level_based;
use crate::nbt_path::nbt_path;
use crate::one_or_many::OneOrMany;
use crate::provider_form::{NumberValue, ProviderForm};
use crate::provider_set_file::ProviderSetFile;
use crate::range_file::RangeFile;
use crate::score_target_file::ScoreTargetFile;
use crate::scores_file::ScoresFile;

#[derive(Debug, Clone, Deserialize)]
#[serde(transparent)]
pub struct ConditionFile(pub(crate) ConditionForm<TypedCondition>);

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum ConditionForm<T> {
    Key(ResourceLocationBuf),
    Inline(Box<T>),
}

impl mcrs_minecraft_resource::RegistryValue for ConditionFile {
    type Registry = mcrs_minecraft_loot::registry_keys::LootCondition;
}

mcrs_minecraft_registries::resolve_as_is!(ConditionFile);

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum Terms<C> {
    Tag(PredicateTag),
    List(OneOrMany<C>),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(try_from = "String")]
pub(crate) struct PredicateTag(pub(crate) TagKeyBuf<LootCondition>);

impl TryFrom<String> for PredicateTag {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let tag = text.strip_prefix('#').ok_or("not a #tag")?;
        let tag = ResourceLocationBuf::read(tag).map_err(|error| error.to_string())?;
        Ok(PredicateTag(TagKeyBuf::from_location(tag)))
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type")]
pub(crate) enum TypedCondition {
    #[serde(rename = "minecraft:inverted", alias = "inverted")]
    Inverted { term: ConditionFile },
    #[serde(rename = "minecraft:any_of", alias = "any_of")]
    AnyOf { terms: Terms<ConditionFile> },
    #[serde(rename = "minecraft:all_of", alias = "all_of")]
    AllOf { terms: Terms<ConditionFile> },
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
        predicate: Option<Box<EntityPredicate<Named>>>,
    },
    #[serde(rename = "minecraft:killed_by_player", alias = "killed_by_player")]
    KilledByPlayer,
    #[serde(rename = "minecraft:survives_explosion", alias = "survives_explosion")]
    SurvivesExplosion,
    #[serde(rename = "minecraft:entity_scores", alias = "entity_scores")]
    EntityScores {
        entity: EntityTarget,
        scores: ScoresFile<IntProviderFile>,
    },
    #[serde(rename = "minecraft:match_block", alias = "match_block")]
    MatchBlock(Box<BlockPredicate<Named>>),
    #[serde(rename = "minecraft:match_tool", alias = "match_tool")]
    MatchTool {
        predicate: Option<Box<ItemPredicate<Named>>>,
    },
    #[serde(rename = "minecraft:table_bonus", alias = "table_bonus")]
    TableBonus {
        enchantment: ResourceLocationBuf,
        #[serde(deserialize_with = "non_empty")]
        chances: Vec<f32>,
    },
    #[serde(
        rename = "minecraft:damage_source_properties",
        alias = "damage_source_properties"
    )]
    DamageSourceProperties {
        predicate: Option<Box<DamageSourcePredicate<Named>>>,
    },
    #[serde(rename = "minecraft:location_check", alias = "location_check")]
    LocationCheck {
        #[serde(rename = "offsetX")]
        offset_x: Option<i32>,
        #[serde(rename = "offsetY")]
        offset_y: Option<i32>,
        #[serde(rename = "offsetZ")]
        offset_z: Option<i32>,
        predicate: Option<Box<LocationPredicate<Named>>>,
    },
    #[serde(rename = "minecraft:weather_check", alias = "weather_check")]
    WeatherCheck {
        raining: Option<bool>,
        thundering: Option<bool>,
    },
    #[serde(rename = "minecraft:time_check", alias = "time_check")]
    TimeCheck {
        clock: ResourceLocationBuf,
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
}

#[derive(Debug, Clone, Deserialize)]
#[serde(transparent)]
pub struct IntProviderFile(pub(crate) ProviderForm<i32, TypedInt>);

impl mcrs_minecraft_resource::RegistryValue for IntProviderFile {
    type Registry = mcrs_minecraft_loot::registry_keys::ContextIntProvider;
}

mcrs_minecraft_registries::resolve_as_is!(IntProviderFile);

type Int = IntProviderFile;

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type")]
pub(crate) enum TypedInt {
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
    Add { inputs: ProviderSetFile<Int> },
    #[serde(rename = "minecraft:mul", alias = "mul")]
    Mul { inputs: ProviderSetFile<Int> },
    #[serde(rename = "minecraft:min", alias = "min")]
    Min { inputs: ProviderSetFile<Int> },
    #[serde(rename = "minecraft:max", alias = "max")]
    Max { inputs: ProviderSetFile<Int> },
    #[serde(rename = "minecraft:avg", alias = "avg")]
    Avg { inputs: ProviderSetFile<Int> },
    #[serde(rename = "minecraft:conditional", alias = "conditional")]
    Conditional {
        condition: ConditionFile,
        on_true: Int,
        on_false: Option<Int>,
    },
    #[serde(rename = "minecraft:number_dispatcher", alias = "number_dispatcher")]
    NumberDispatcher {
        cases: Vec<DispatchCaseFile<Int>>,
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
        #[serde(deserialize_with = "nbt_path")]
        path: NbtPath,
        fallback: Option<Int>,
    },
    #[serde(rename = "minecraft:binomial", alias = "binomial")]
    Binomial { n: Int, p: FloatProviderFile },
    #[serde(rename = "minecraft:score", alias = "score")]
    Score {
        target: ScoreTargetFile,
        score: String,
        fallback: Option<Int>,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(transparent)]
pub struct FloatProviderFile(pub(crate) ProviderForm<f32, TypedFloat>);

impl mcrs_minecraft_resource::RegistryValue for FloatProviderFile {
    type Registry = mcrs_minecraft_loot::registry_keys::ContextFloatProvider;
}

mcrs_minecraft_registries::resolve_as_is!(FloatProviderFile);

type Float = FloatProviderFile;

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type")]
pub(crate) enum TypedFloat {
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
    Add { inputs: ProviderSetFile<Float> },
    #[serde(rename = "minecraft:mul", alias = "mul")]
    Mul { inputs: ProviderSetFile<Float> },
    #[serde(rename = "minecraft:min", alias = "min")]
    Min { inputs: ProviderSetFile<Float> },
    #[serde(rename = "minecraft:max", alias = "max")]
    Max { inputs: ProviderSetFile<Float> },
    #[serde(rename = "minecraft:avg", alias = "avg")]
    Avg { inputs: ProviderSetFile<Float> },
    #[serde(rename = "minecraft:length", alias = "length")]
    Length { inputs: ProviderSetFile<Float> },
    #[serde(rename = "minecraft:conditional", alias = "conditional")]
    Conditional {
        condition: ConditionFile,
        on_true: Float,
        on_false: Option<Float>,
    },
    #[serde(rename = "minecraft:number_dispatcher", alias = "number_dispatcher")]
    NumberDispatcher {
        cases: Vec<DispatchCaseFile<Float>>,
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
        #[serde(deserialize_with = "nbt_path")]
        path: NbtPath,
        fallback: Option<Float>,
    },
    #[serde(rename = "minecraft:enchantment_level", alias = "enchantment_level")]
    EnchantmentLevel {
        #[serde(deserialize_with = "checked_level_based")]
        amount: LevelBasedValue,
    },
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct DispatchCaseFile<P> {
    pub(crate) condition: ConditionFile,
    pub(crate) value: P,
}

fn non_empty<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<f32>, D::Error> {
    let chances = Vec::<f32>::deserialize(deserializer)?;
    if chances.is_empty() {
        return Err(D::Error::invalid_length(0, &"at least one chance"));
    }
    Ok(chances)
}

fn unit_interval<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    let chance = f32::deserialize(deserializer)?;
    if (0.0..=1.0).contains(&chance) {
        Ok(chance)
    } else {
        Err(D::Error::custom("a chance outside 0 to 1"))
    }
}
