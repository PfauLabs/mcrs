use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};
use std::collections::BTreeMap;
use std::fmt;

use mcrs_minecraft_codec::{Bounded, default_true, int_value, is_default, is_true};
use mcrs_minecraft_core::Rotation;
use mcrs_minecraft_data_value::data_value;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_environment_key::registry_keys::Timeline;
use mcrs_minecraft_environment_key::registry_keys::WorldClock;
use mcrs_minecraft_game_rule::{GameRuleDefinition, GameRuleValueType};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_registries::{Ref, Refs, Resolved, registry_value};
use serde::de::{DeserializeSeed, Error as _, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

type EnvironmentRef<M = Resolved> =
    Ref<M, crate::registry_keys::TestEnvironment, TestEnvironment<M>>;

#[registry_value]
#[data_value(registry = crate::test_environment_definition_type_keys::TestEnvironmentDefinitionType)]
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TestEnvironment<M: Refs = Resolved> {
    AllOf {
        definitions: Vec<EnvironmentRef<M>>,
    },
    ClockTime {
        clock: M::Id<WorldClock>,
        time: Bounded<0, { i32::MAX }>,
    },
    #[data_value(Difficulty)]
    SetDifficulty {
        difficulty: Difficulty,
    },
    #[data_value(Function)]
    Functions {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        setup: Option<ResourceLocationBuf>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        teardown: Option<ResourceLocationBuf>,
    },
    #[data_value(GameRules)]
    SetGameRules {
        rules: GameRuleMap,
    },
    #[data_value(TimelineAttributes)]
    Timelines {
        timelines: Vec<M::Id<Timeline>>,
    },
    Weather {
        weather: Weather,
    },
}

impl mcrs_minecraft_resource::RegistryValue for TestEnvironment {
    type Registry = crate::registry_keys::TestEnvironment;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Difficulty {
    Peaceful,
    Easy,
    Normal,
    Hard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Weather {
    Clear,
    Rain,
    Thunder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GameRuleValue {
    Bool(bool),
    Int(i32),
}

impl Serialize for GameRuleValue {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match *self {
            GameRuleValue::Bool(value) => s.serialize_bool(value),
            GameRuleValue::Int(value) => s.serialize_i32(value),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct RuleKind(GameRuleValueType);

impl<'de> DeserializeSeed<'de> for RuleKind {
    type Value = GameRuleValue;

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<GameRuleValue, D::Error> {
        match self.0 {
            GameRuleValueType::Bool { .. } => bool::deserialize(d).map(GameRuleValue::Bool),
            GameRuleValueType::Int { min, max, .. } => {
                let value = int_value(d)?;
                if !(min..=max).contains(&value) {
                    return Err(D::Error::custom(format_args!(
                        "Value {value} outside of range [{min}:{max}]"
                    )));
                }
                Ok(GameRuleValue::Int(value))
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct GameRuleMap(pub(crate) BTreeMap<GameRule, GameRuleValue>);

impl Serialize for GameRuleMap {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(&self.0)
    }
}

impl<'de> Deserialize<'de> for GameRuleMap {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct RulesVisitor;

        impl<'de> Visitor<'de> for RulesVisitor {
            type Value = GameRuleMap;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a map of game rules to their values")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<GameRuleMap, A::Error> {
                let mut rules = BTreeMap::new();
                while let Some(name) = map.next_key::<ResourceLocationBuf>()? {
                    let rule = GameRule::read(name.as_str())
                        .ok_or_else(|| A::Error::custom(format_args!("{name} is no GameRule")))?;
                    let value = map
                        .next_value_seed(RuleKind(GameRuleDefinition::of(rule).value))
                        .map_err(|e| A::Error::custom(format_args!("game rule {name}: {e}")))?;
                    rules.insert(rule, value);
                }
                Ok(GameRuleMap(rules))
            }
        }

        d.deserialize_map(RulesVisitor)
    }
}

type Positive = Bounded<1, { i32::MAX }, 1>;
type NonNegative = Bounded<0, { i32::MAX }, 0>;
type Padding = Bounded<0, 128, 0>;

fn overworld() -> ResourceKeyBuf<Dimension> {
    mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD.into()
}

fn is_overworld(dimension: &ResourceKeyBuf<Dimension>) -> bool {
    *dimension == mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD
}

fn unrotated() -> Rotation {
    Rotation::None
}

fn is_unrotated(rotation: &Rotation) -> bool {
    *rotation == Rotation::None
}

macro_rules! test_instance {
    ($name:ident { $($head:tt)* }) => {
        #[registry_value]
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        pub(crate) struct $name<M: Refs = Resolved> {
            $($head)*
            pub(crate) environment: EnvironmentRef<M>,
            #[serde(default = "overworld", skip_serializing_if = "is_overworld")]
            pub(crate) dimension: ResourceKeyBuf<Dimension>,
            pub(crate) structure: ResourceLocationBuf,
            pub(crate) max_ticks: Positive,
            #[serde(default, skip_serializing_if = "is_default")]
            pub(crate) setup_ticks: NonNegative,
            #[serde(default = "default_true", skip_serializing_if = "is_true")]
            pub(crate) required: bool,
            #[serde(default = "unrotated", skip_serializing_if = "is_unrotated")]
            pub(crate) rotation: Rotation,
            #[serde(default, skip_serializing_if = "is_default")]
            pub(crate) manual_only: bool,
            #[serde(default, skip_serializing_if = "is_default")]
            pub(crate) max_attempts: Positive,
            #[serde(default, skip_serializing_if = "is_default")]
            pub(crate) required_successes: Positive,
            #[serde(default, skip_serializing_if = "is_default")]
            pub(crate) sky_access: bool,
            #[serde(default, skip_serializing_if = "is_default")]
            pub(crate) padding: Padding,
        }
    };
}

test_instance!(BlockBasedTest {});
test_instance!(FunctionTest {
    pub(crate) function: ResourceLocationBuf,
});

#[registry_value]
#[data_value(registry = crate::test_instance_type_keys::TestInstanceType)]
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TestInstance<M: Refs = Resolved> {
    BlockBased(BlockBasedTest<M>),
    Function(FunctionTest<M>),
}

impl mcrs_minecraft_resource::RegistryValue for TestInstance {
    type Registry = crate::registry_keys::TestInstance;
}
