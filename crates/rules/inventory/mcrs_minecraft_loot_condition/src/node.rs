use core::iter;
use core::num::NonZeroI64;

use glam::DVec3;
use mcrs_minecraft_enchantment::level_based_value::LevelBasedValue;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_environment_key::registry_keys::WorldClock;
use mcrs_minecraft_item_predicate::BakedItemPredicate;
use mcrs_minecraft_location_predicate::{BakedBlockPredicate, BakedLocationPredicate};
use mcrs_minecraft_nbt_path::NbtPath;
use mcrs_minecraft_predicate::{BakedDamageSourcePredicate, BakedEntityPredicate};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource_id::Id;

use crate::attribute_check::AttributeCheck;
use crate::context_param::ContextParam;
use crate::context_params::ContextParams;
use crate::enchanted_bonus::EnchantedBonus;
use crate::number_range::NumberRange;

#[derive(Debug, Clone, PartialEq)]
pub enum Condition {
    Never,
    Named {
        index: usize,
        reads: ContextParams,
    },
    Inverted(Box<Condition>),
    AnyOf(Box<[Condition]>),
    AllOf(Box<[Condition]>),
    SurvivesExplosion,
    RandomChance(FloatProvider),
    TableBonus {
        enchantment: Option<Id<Enchantment>>,
        chances: Box<[f32]>,
    },
    MatchBlock {
        predicate: Box<BakedBlockPredicate>,
        reads: ContextParams,
    },
    MatchTool(Option<Box<BakedItemPredicate>>),
    LocationCheck {
        offset: DVec3,
        predicate: Option<Box<BakedLocationPredicate>>,
    },
    EntityProperties {
        target: ContextParam,
        predicate: Option<Box<BakedEntityPredicate>>,
    },
    EnchantedBonus(Box<EnchantedBonus>),
    KilledByPlayer,
    EntityScores {
        target: ContextParam,
        scores: Box<[ObjectiveTest]>,
    },
    DamageSourceProperties(Option<Box<BakedDamageSourcePredicate>>),
    WeatherCheck {
        raining: Option<bool>,
        thundering: Option<bool>,
    },
    TimeCheck(Box<TimeCheck>),
    IntValueCheck(Box<ValueCheck<IntProvider>>),
    FloatValueCheck(Box<ValueCheck<FloatProvider>>),
    EnchantmentActiveCheck {
        active: bool,
    },
    EnvironmentAttributeCheck(Box<AttributeCheck>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ObjectiveTest {
    pub objective: Box<str>,
    pub range: NumberRange<IntProvider>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TimeCheck {
    pub clock: Option<Id<WorldClock>>,
    pub period: Option<NonZeroI64>,
    pub value: NumberRange<IntProvider>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ValueCheck<P> {
    pub value: P,
    pub test: NumberRange<P>,
}

impl<P> ValueCheck<P> {
    pub fn providers(&self) -> impl Iterator<Item = &P> {
        self.test.providers().chain(iter::once(&self.value))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WeightedEntry<N> {
    pub weight: i32,
    pub data: N,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScoreTarget {
    Entity(ContextParam),
    Name(Box<str>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnvironmentRead<T> {
    pub attribute: EnvironmentAttribute,
    pub positional: bool,
    pub default: T,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EnvironmentNumber {
    Int(i32),
    Float(f32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct DispatchCase<N> {
    pub condition: Condition,
    pub value: N,
}

#[derive(Debug, Clone, PartialEq)]
pub enum IntProvider {
    Fault,
    Constant(i32),
    Named {
        index: usize,
        reads: ContextParams,
    },
    Unary(IntUnary, Box<IntProvider>),
    FromFloat(Box<FloatProvider>),
    Binary(IntBinary, Box<IntProvider>, Box<IntProvider>),
    Pow(Box<IntProvider>, Box<IntProvider>),
    Uniform(Box<IntProvider>, Box<IntProvider>),
    Aggregate(IntAggregate, Box<[IntProvider]>),
    Conditional {
        condition: Box<Condition>,
        on_true: Box<IntProvider>,
        on_false: Box<IntProvider>,
    },
    Dispatcher {
        cases: Box<[DispatchCase<IntProvider>]>,
        default: Box<IntProvider>,
    },
    WeightedList {
        total: i32,
        entries: Box<[WeightedEntry<IntProvider>]>,
    },
    Environment(EnvironmentRead<i32>),
    Storage {
        storage: ResourceLocationBuf,
        path: NbtPath,
        fallback: Box<IntProvider>,
    },
    Binomial(Box<IntProvider>, Box<FloatProvider>),
    Score {
        target: ScoreTarget,
        objective: Box<str>,
        fallback: Box<IntProvider>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntUnary {
    Abs,
    Negate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntBinary {
    Sub,
    Mod,
    FloorMod,
    Div,
    FloorDiv,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntAggregate {
    Add,
    Mul,
    Min,
    Max,
    Avg,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FloatProvider {
    Fault,
    Constant(f32),
    Named {
        index: usize,
        reads: ContextParams,
    },
    Unary(FloatUnary, Box<FloatProvider>),
    FromInt(Box<IntProvider>),
    Binary(FloatBinary, Box<FloatProvider>, Box<FloatProvider>),
    Mod(Box<FloatProvider>, Box<FloatProvider>),
    Pow(Box<FloatProvider>, Box<FloatProvider>),
    Uniform(Box<FloatProvider>, Box<FloatProvider>),
    Aggregate(FloatAggregate, Box<[FloatProvider]>),
    Conditional {
        condition: Box<Condition>,
        on_true: Box<FloatProvider>,
        on_false: Box<FloatProvider>,
    },
    Dispatcher {
        cases: Box<[DispatchCase<FloatProvider>]>,
        default: Box<FloatProvider>,
    },
    WeightedList {
        total: i32,
        entries: Box<[WeightedEntry<FloatProvider>]>,
    },
    Environment(EnvironmentRead<EnvironmentNumber>),
    Storage {
        storage: ResourceLocationBuf,
        path: NbtPath,
        fallback: Box<FloatProvider>,
    },
    EnchantmentLevel(LevelBasedValue),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatUnary {
    Abs,
    Negate,
    Floor,
    Ceil,
    Round,
    Truncate,
    Sqrt,
    Sin,
    Cos,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatBinary {
    Sub,
    Div,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatAggregate {
    Add,
    Mul,
    Min,
    Max,
    Avg,
    Length,
}

impl Condition {
    pub fn reads(&self) -> ContextParams {
        match self {
            Condition::Never => ContextParams::EMPTY,
            Condition::Named { reads, .. } | Condition::MatchBlock { reads, .. } => *reads,
            Condition::Inverted(term) => term.reads(),
            Condition::AnyOf(terms) | Condition::AllOf(terms) => {
                terms.iter().fold(ContextParams::EMPTY, |reads, term| {
                    reads.union(term.reads())
                })
            }
            Condition::SurvivesExplosion => ContextParams::of(&[ContextParam::ExplosionRadius]),
            Condition::RandomChance(chance) => chance.reads(),
            Condition::TableBonus { .. } | Condition::MatchTool(_) => {
                ContextParams::of(&[ContextParam::Tool])
            }
            Condition::LocationCheck { .. } => ContextParams::of(&[ContextParam::Origin]),
            Condition::EntityProperties { target, .. } => {
                ContextParams::of(&[*target, ContextParam::Origin])
            }
            Condition::EnchantedBonus(_) => ContextParams::of(&[ContextParam::AttackingEntity]),
            Condition::KilledByPlayer => ContextParams::of(&[ContextParam::LastDamagePlayer]),
            Condition::EntityScores { target, scores } => union(
                scores
                    .iter()
                    .flat_map(|score| score.range.providers())
                    .map(IntProvider::reads),
            )
            .with(*target),
            Condition::DamageSourceProperties(_) => {
                ContextParams::of(&[ContextParam::DamageSource, ContextParam::Origin])
            }
            Condition::WeatherCheck { .. } => ContextParams::EMPTY,
            Condition::TimeCheck(time) => time.reads(),
            Condition::IntValueCheck(check) => union(check.providers().map(IntProvider::reads)),
            Condition::FloatValueCheck(check) => union(check.providers().map(FloatProvider::reads)),
            Condition::EnchantmentActiveCheck { .. } => {
                ContextParams::of(&[ContextParam::EnchantmentActive])
            }
            Condition::EnvironmentAttributeCheck(check) => environment_reads(check.positional()),
        }
    }
}

impl TimeCheck {
    fn reads(&self) -> ContextParams {
        union(self.value.providers().map(IntProvider::reads))
    }
}

impl IntProvider {
    pub fn reads(&self) -> ContextParams {
        match self {
            IntProvider::Fault | IntProvider::Constant(_) => ContextParams::EMPTY,
            IntProvider::Named { reads, .. } => *reads,
            IntProvider::Unary(_, input) => input.reads(),
            IntProvider::FromFloat(input) => input.reads(),
            IntProvider::Binary(_, first, second)
            | IntProvider::Pow(first, second)
            | IntProvider::Uniform(first, second) => first.reads().union(second.reads()),
            IntProvider::Aggregate(_, inputs) => union(inputs.iter().map(IntProvider::reads)),
            IntProvider::Conditional {
                condition,
                on_true,
                on_false,
            } => condition
                .reads()
                .union(on_true.reads())
                .union(on_false.reads()),
            IntProvider::Dispatcher { cases, default } => union(
                cases
                    .iter()
                    .map(|case| case.condition.reads().union(case.value.reads())),
            )
            .union(default.reads()),
            IntProvider::WeightedList { entries, .. } => {
                union(entries.iter().map(|entry| entry.data.reads()))
            }
            IntProvider::Environment(read) => environment_reads(read.positional),
            IntProvider::Storage { fallback, .. } => fallback.reads(),
            IntProvider::Binomial(n, p) => n.reads().union(p.reads()),
            IntProvider::Score {
                target, fallback, ..
            } => score_reads(target).union(fallback.reads()),
        }
    }
}

fn union(reads: impl Iterator<Item = ContextParams>) -> ContextParams {
    reads.fold(ContextParams::EMPTY, ContextParams::union)
}

fn environment_reads(positional: bool) -> ContextParams {
    if positional {
        ContextParams::of(&[ContextParam::Origin])
    } else {
        ContextParams::EMPTY
    }
}

fn score_reads(target: &ScoreTarget) -> ContextParams {
    match target {
        ScoreTarget::Entity(param) => ContextParams::of(&[*param]),
        ScoreTarget::Name(_) => ContextParams::EMPTY,
    }
}

impl FloatProvider {
    pub fn reads(&self) -> ContextParams {
        match self {
            FloatProvider::Fault | FloatProvider::Constant(_) => ContextParams::EMPTY,
            FloatProvider::Named { reads, .. } => *reads,
            FloatProvider::Unary(_, input) => input.reads(),
            FloatProvider::FromInt(input) => input.reads(),
            FloatProvider::Binary(_, first, second)
            | FloatProvider::Mod(first, second)
            | FloatProvider::Pow(first, second)
            | FloatProvider::Uniform(first, second) => first.reads().union(second.reads()),
            FloatProvider::Aggregate(_, inputs) => union(inputs.iter().map(FloatProvider::reads)),
            FloatProvider::Conditional {
                condition,
                on_true,
                on_false,
            } => condition
                .reads()
                .union(on_true.reads())
                .union(on_false.reads()),
            FloatProvider::Dispatcher { cases, default } => union(
                cases
                    .iter()
                    .map(|case| case.condition.reads().union(case.value.reads())),
            )
            .union(default.reads()),
            FloatProvider::WeightedList { entries, .. } => {
                union(entries.iter().map(|entry| entry.data.reads()))
            }
            FloatProvider::Environment(read) => environment_reads(read.positional),
            FloatProvider::Storage { fallback, .. } => fallback.reads(),
            FloatProvider::EnchantmentLevel(_) => {
                ContextParams::of(&[ContextParam::EnchantmentLevel])
            }
        }
    }
}
