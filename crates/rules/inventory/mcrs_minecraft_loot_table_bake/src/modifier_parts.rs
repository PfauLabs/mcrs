use core::fmt;

use std::collections::BTreeMap;

use mcrs_minecraft_codec::RgbInt;
use mcrs_minecraft_item_equipment::SlotGroup;
use mcrs_minecraft_loot_condition_bake::{FloatProviderFile, IntProviderFile};
use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::Deserialize;

use crate::list_operation;

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum LimitFile {
    Exact(i32),
    Range {
        min: Option<IntProviderFile>,
        max: Option<IntProviderFile>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(tag = "formula")]
pub enum BonusFormula {
    #[serde(rename = "minecraft:ore_drops", alias = "ore_drops")]
    OreDrops {
        #[serde(default)]
        parameters: NoParameters,
    },
    #[serde(
        rename = "minecraft:uniform_bonus_count",
        alias = "uniform_bonus_count"
    )]
    UniformBonusCount { parameters: UniformParameters },
    #[serde(
        rename = "minecraft:binomial_with_bonus_count",
        alias = "binomial_with_bonus_count"
    )]
    BinomialWithBonusCount { parameters: BinomialParameters },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub struct NoParameters {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct UniformParameters {
    #[serde(rename = "bonusMultiplier")]
    pub bonus_multiplier: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct BinomialParameters {
    pub extra: i32,
    pub probability: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum ColorFile {
    Provider(IntProviderFile),
    Rgb(RgbInt),
}

#[derive(Debug, Clone, Deserialize)]
pub struct AttributeFile {
    pub attribute: ResourceLocationBuf,
    pub id: ResourceLocationBuf,
    pub amount: FloatProviderFile,
    pub operation: AttributeOperation,
    pub slot: SlotsFile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum AttributeOperation {
    #[serde(rename = "add_value")]
    Value,
    #[serde(rename = "add_multiplied_base")]
    MultipliedBase,
    #[serde(rename = "add_multiplied_total")]
    MultipliedTotal,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum SlotsFile {
    Many(#[serde(deserialize_with = "list_operation::not_empty")] Vec<SlotGroup>),
    One(SlotGroup),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityTarget {
    This,
    Attacker,
    DirectAttacker,
    AttackingPlayer,
    TargetEntity,
    InteractingEntity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CopySource {
    This,
    Attacker,
    DirectAttacker,
    AttackingPlayer,
    TargetEntity,
    InteractingEntity,
    BlockEntity,
    Tool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextTarget {
    This,
    Attacker,
    DirectAttacker,
    AttackingPlayer,
    TargetEntity,
    InteractingEntity,
    BlockEntity,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameTarget {
    #[default]
    CustomName,
    ItemName,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StewEffectFile {
    #[serde(rename = "type")]
    pub effect: ResourceLocationBuf,
    pub duration: IntProviderFile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum ContentsComponent {
    #[serde(rename = "minecraft:container", alias = "container")]
    Container,
    #[serde(rename = "minecraft:bundle_contents", alias = "bundle_contents")]
    BundleContents,
    #[serde(
        rename = "minecraft:charged_projectiles",
        alias = "charged_projectiles"
    )]
    ChargedProjectiles,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum NbtSourceFile {
    Target(ContextTarget),
    Typed(NbtSourceKind),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type")]
pub enum NbtSourceKind {
    #[serde(rename = "minecraft:storage", alias = "storage")]
    Storage { source: ResourceLocationBuf },
    #[serde(rename = "minecraft:context", alias = "context")]
    Context { target: ContextTarget },
}

#[derive(Debug, Clone, Deserialize)]
pub struct CopyOperationFile {
    pub source: String,
    pub target: String,
    pub op: CopyOp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CopyOp {
    Replace,
    Append,
    Merge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FireworkShape {
    SmallBall,
    LargeBall,
    Star,
    Creeper,
    Burst,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(transparent)]
pub struct KeyedFlags(pub BTreeMap<ResourceLocationBuf, bool>);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "u8")]
pub struct Generation(pub u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenerationOutOfRange;

impl fmt::Display for GenerationOutOfRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a generation above 3")
    }
}

impl core::error::Error for GenerationOutOfRange {}

impl TryFrom<u8> for Generation {
    type Error = GenerationOutOfRange;

    fn try_from(generation: u8) -> Result<Self, Self::Error> {
        if generation <= 3 {
            Ok(Self(generation))
        } else {
            Err(GenerationOutOfRange)
        }
    }
}
