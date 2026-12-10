use core::iter;
use core::num::NonZeroI64;

use glam::DVec3;
use mcrs_minecraft_enchantment::level_based_value::LevelBasedValue;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_environment_key::registry_keys::WorldClock;
use mcrs_minecraft_nbt_path::NbtPath;
use mcrs_minecraft_predicate::{
    BakedBlockPredicate, BakedDamageSourcePredicate, BakedEntityPredicate, BakedItemPredicate,
    BakedLocationPredicate,
};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource_id::Id;

use crate::attribute_check::AttributeCheck;
use crate::context_param::ContextParam;
use crate::context_params::ContextParams;
use crate::enchanted_bonus::EnchantedBonus;
use crate::environment_read::{EnvironmentNumber, EnvironmentRead};
use crate::number_range::NumberRange;
use crate::score_target::ScoreTarget;
use crate::weighted_entry::WeightedEntry;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Test {
    Never,
    Named {
        index: usize,
        reads: ContextParams,
    },
    Inverted(Box<Test>),
    AnyOf(Box<[Test]>),
    AllOf(Box<[Test]>),
    SurvivesExplosion,
    RandomChance(FloatNode),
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
    IntValueCheck(Box<ValueCheck<IntNode>>),
    FloatValueCheck(Box<ValueCheck<FloatNode>>),
    EnchantmentActiveCheck {
        active: bool,
    },
    EnvironmentAttributeCheck(Box<AttributeCheck>),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ObjectiveTest {
    pub(crate) objective: Box<str>,
    pub(crate) range: NumberRange<IntNode>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TimeCheck {
    pub(crate) clock: Option<Id<WorldClock>>,
    pub(crate) period: Option<NonZeroI64>,
    pub(crate) value: NumberRange<IntNode>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ValueCheck<P> {
    pub(crate) value: P,
    pub(crate) test: NumberRange<P>,
}

impl<P> ValueCheck<P> {
    pub(crate) fn providers(&self) -> impl Iterator<Item = &P> {
        self.test.providers().chain(iter::once(&self.value))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DispatchCase<N> {
    pub(crate) condition: Test,
    pub(crate) value: N,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum IntNode {
    Fault,
    Constant(i32),
    Named {
        index: usize,
        reads: ContextParams,
    },
    Unary(IntUnary, Box<IntNode>),
    FromFloat(Box<FloatNode>),
    Binary(IntBinary, Box<IntNode>, Box<IntNode>),
    Pow(Box<IntNode>, Box<IntNode>),
    Uniform(Box<IntNode>, Box<IntNode>),
    Aggregate(IntAggregate, Box<[IntNode]>),
    Conditional {
        condition: Box<Test>,
        on_true: Box<IntNode>,
        on_false: Box<IntNode>,
    },
    Dispatcher {
        cases: Box<[DispatchCase<IntNode>]>,
        default: Box<IntNode>,
    },
    WeightedList {
        total: i32,
        entries: Box<[WeightedEntry<IntNode>]>,
    },
    Environment(EnvironmentRead<i32>),
    Storage {
        storage: ResourceLocationBuf,
        path: NbtPath,
        fallback: Box<IntNode>,
    },
    Binomial(Box<IntNode>, Box<FloatNode>),
    Score {
        target: ScoreTarget,
        objective: Box<str>,
        fallback: Box<IntNode>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IntUnary {
    Abs,
    Negate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IntBinary {
    Sub,
    Mod,
    FloorMod,
    Div,
    FloorDiv,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IntAggregate {
    Add,
    Mul,
    Min,
    Max,
    Avg,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum FloatNode {
    Fault,
    Constant(f32),
    Named {
        index: usize,
        reads: ContextParams,
    },
    Unary(FloatUnary, Box<FloatNode>),
    FromInt(Box<IntNode>),
    Binary(FloatBinary, Box<FloatNode>, Box<FloatNode>),
    Mod(Box<FloatNode>, Box<FloatNode>),
    Pow(Box<FloatNode>, Box<FloatNode>),
    Uniform(Box<FloatNode>, Box<FloatNode>),
    Aggregate(FloatAggregate, Box<[FloatNode]>),
    Conditional {
        condition: Box<Test>,
        on_true: Box<FloatNode>,
        on_false: Box<FloatNode>,
    },
    Dispatcher {
        cases: Box<[DispatchCase<FloatNode>]>,
        default: Box<FloatNode>,
    },
    WeightedList {
        total: i32,
        entries: Box<[WeightedEntry<FloatNode>]>,
    },
    Environment(EnvironmentRead<EnvironmentNumber>),
    Storage {
        storage: ResourceLocationBuf,
        path: NbtPath,
        fallback: Box<FloatNode>,
    },
    EnchantmentLevel(LevelBasedValue),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FloatUnary {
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
pub(crate) enum FloatBinary {
    Sub,
    Div,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FloatAggregate {
    Add,
    Mul,
    Min,
    Max,
    Avg,
    Length,
}

impl Test {
    pub(crate) fn reads(&self) -> ContextParams {
        match self {
            Test::Never => ContextParams::EMPTY,
            Test::Named { reads, .. } | Test::MatchBlock { reads, .. } => *reads,
            Test::Inverted(term) => term.reads(),
            Test::AnyOf(terms) | Test::AllOf(terms) => {
                terms.iter().fold(ContextParams::EMPTY, |reads, term| {
                    reads.union(term.reads())
                })
            }
            Test::SurvivesExplosion => ContextParams::of(&[ContextParam::ExplosionRadius]),
            Test::RandomChance(chance) => chance.reads(),
            Test::TableBonus { .. } | Test::MatchTool(_) => {
                ContextParams::of(&[ContextParam::Tool])
            }
            Test::LocationCheck { .. } => ContextParams::of(&[ContextParam::Origin]),
            Test::EntityProperties { target, .. } => {
                ContextParams::of(&[*target, ContextParam::Origin])
            }
            Test::EnchantedBonus(_) => ContextParams::of(&[ContextParam::AttackingEntity]),
            Test::KilledByPlayer => ContextParams::of(&[ContextParam::LastDamagePlayer]),
            Test::EntityScores { target, scores } => union(
                scores
                    .iter()
                    .flat_map(|score| score.range.providers())
                    .map(IntNode::reads),
            )
            .with(*target),
            Test::DamageSourceProperties(_) => {
                ContextParams::of(&[ContextParam::DamageSource, ContextParam::Origin])
            }
            Test::WeatherCheck { .. } => ContextParams::EMPTY,
            Test::TimeCheck(time) => time.reads(),
            Test::IntValueCheck(check) => union(check.providers().map(IntNode::reads)),
            Test::FloatValueCheck(check) => union(check.providers().map(FloatNode::reads)),
            Test::EnchantmentActiveCheck { .. } => {
                ContextParams::of(&[ContextParam::EnchantmentActive])
            }
            Test::EnvironmentAttributeCheck(check) => environment_reads(check.positional()),
        }
    }
}

impl TimeCheck {
    fn reads(&self) -> ContextParams {
        union(self.value.providers().map(IntNode::reads))
    }
}

impl IntNode {
    pub(crate) fn reads(&self) -> ContextParams {
        match self {
            IntNode::Fault | IntNode::Constant(_) => ContextParams::EMPTY,
            IntNode::Named { reads, .. } => *reads,
            IntNode::Unary(_, input) => input.reads(),
            IntNode::FromFloat(input) => input.reads(),
            IntNode::Binary(_, first, second)
            | IntNode::Pow(first, second)
            | IntNode::Uniform(first, second) => first.reads().union(second.reads()),
            IntNode::Aggregate(_, inputs) => union(inputs.iter().map(IntNode::reads)),
            IntNode::Conditional {
                condition,
                on_true,
                on_false,
            } => condition
                .reads()
                .union(on_true.reads())
                .union(on_false.reads()),
            IntNode::Dispatcher { cases, default } => union(
                cases
                    .iter()
                    .map(|case| case.condition.reads().union(case.value.reads())),
            )
            .union(default.reads()),
            IntNode::WeightedList { entries, .. } => {
                union(entries.iter().map(|entry| entry.data.reads()))
            }
            IntNode::Environment(read) => environment_reads(read.positional),
            IntNode::Storage { fallback, .. } => fallback.reads(),
            IntNode::Binomial(n, p) => n.reads().union(p.reads()),
            IntNode::Score {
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

impl FloatNode {
    pub(crate) fn reads(&self) -> ContextParams {
        match self {
            FloatNode::Fault | FloatNode::Constant(_) => ContextParams::EMPTY,
            FloatNode::Named { reads, .. } => *reads,
            FloatNode::Unary(_, input) => input.reads(),
            FloatNode::FromInt(input) => input.reads(),
            FloatNode::Binary(_, first, second)
            | FloatNode::Mod(first, second)
            | FloatNode::Pow(first, second)
            | FloatNode::Uniform(first, second) => first.reads().union(second.reads()),
            FloatNode::Aggregate(_, inputs) => union(inputs.iter().map(FloatNode::reads)),
            FloatNode::Conditional {
                condition,
                on_true,
                on_false,
            } => condition
                .reads()
                .union(on_true.reads())
                .union(on_false.reads()),
            FloatNode::Dispatcher { cases, default } => union(
                cases
                    .iter()
                    .map(|case| case.condition.reads().union(case.value.reads())),
            )
            .union(default.reads()),
            FloatNode::WeightedList { entries, .. } => {
                union(entries.iter().map(|entry| entry.data.reads()))
            }
            FloatNode::Environment(read) => environment_reads(read.positional),
            FloatNode::Storage { fallback, .. } => fallback.reads(),
            FloatNode::EnchantmentLevel(_) => ContextParams::of(&[ContextParam::EnchantmentLevel]),
        }
    }
}
