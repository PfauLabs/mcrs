use core::num::NonZeroI32;

use glam::DVec3;
use mcrs_minecraft_environment_attribute::{AttributeValue, PlainValue};
use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use mcrs_minecraft_item_predicate::ItemSubject;
use mcrs_minecraft_loot_condition_file::{AttributeCheck, EnvironmentNumber, EnvironmentRead};
use mcrs_minecraft_numeric::{Divisor, max_f32, min_f32, pow_f32};
use mcrs_minecraft_predicate::{BakedDamageSourcePredicate, PredicateScratch, PredicateTables};
use mcrs_minecraft_random::Random;
use mcrs_minecraft_trig::Sine;

use crate::context_param::ContextParam;
use crate::loot_inputs::LootInputs;
use crate::loot_world::{EnvironmentView, LootWorld, ScoreHolder, WeatherView};
use crate::node::{
    Condition, DispatchCase, FloatAggregate, FloatBinary, FloatProvider, FloatUnary, IntAggregate,
    IntBinary, IntProvider, IntUnary, ObjectiveTest, ScoreTarget, TimeCheck, ValueCheck,
    WeightedEntry,
};

pub struct ConditionEvaluation<'e, 'i, 'c, E, W, R> {
    inputs: LootInputs<'i, 'c, E, W>,
    random: &'e mut R,
    scratch: &'e mut PredicateScratch,
}

impl<'e, 'i, 'c, E: Copy, W: LootWorld<Entity = E>, R: Random>
    ConditionEvaluation<'e, 'i, 'c, E, W, R>
{
    pub fn new(
        inputs: LootInputs<'i, 'c, E, W>,
        random: &'e mut R,
        scratch: &'e mut PredicateScratch,
    ) -> Self {
        Self {
            inputs,
            random,
            scratch,
        }
    }

    pub fn test(&mut self, test: &Condition) -> bool {
        let LootInputs {
            named,
            context,
            world,
        } = self.inputs;
        match test {
            Condition::Never => false,
            Condition::Named { index, .. } => named
                .predicates
                .get(*index)
                .is_some_and(|entry| self.test(&entry.node)),
            Condition::Inverted(term) => !self.test(term),
            Condition::AnyOf(terms) => terms.iter().any(|term| self.test(term)),
            Condition::AllOf(terms) => terms.iter().all(|term| self.test(term)),
            Condition::SurvivesExplosion => context
                .explosion_radius
                .is_none_or(|radius| self.random.next_f32() <= 1.0 / radius),
            Condition::RandomChance(chance) => {
                let chance = self.read_float(chance);
                self.random.next_f32() < chance
            }
            Condition::TableBonus {
                enchantment,
                chances,
            } => {
                let level = context
                    .tool
                    .zip(*enchantment)
                    .map_or(0, |(tool, enchantment)| tool.level(enchantment));
                let level = usize::try_from(level).unwrap_or(usize::MAX);
                let last = chances.len().saturating_sub(1);
                chances
                    .get(level.min(last))
                    .is_some_and(|&chance| self.random.next_f32() < chance)
            }
            Condition::MatchBlock { predicate, .. } => context
                .block_state
                .is_some_and(|state| predicate.matches_state(Some(state), context.block_entity)),
            Condition::MatchTool(predicate) => context.tool.is_some_and(|tool| {
                predicate.as_ref().is_none_or(|predicate| {
                    predicate.matches(ItemSubject::from(tool), &named.items)
                })
            }),
            Condition::LocationCheck { offset, predicate } => {
                context.origin.is_some_and(|origin| {
                    let Some(predicate) = predicate else {
                        return true;
                    };
                    named.smoke.as_ref().is_ok_and(|smoke| {
                        predicate.matches(
                            world,
                            origin + *offset,
                            smoke,
                            self.scratch.block_entity(),
                        )
                    })
                })
            }
            Condition::EntityProperties { target, predicate } => {
                let Some(predicate) = predicate else {
                    return true;
                };
                named.smoke.as_ref().is_ok_and(|smoke| {
                    let entity = context.entity(*target).copied();
                    let tables = PredicateTables::new(smoke, &named.items);
                    predicate.matches(world, context.origin, entity, tables, self.scratch)
                })
            }
            Condition::EnchantedBonus(bonus) => {
                let chance = bonus.chance(world, context.attacking_entity);
                self.random.next_f32() < chance
            }
            Condition::KilledByPlayer => context.last_damage_player.is_some(),
            Condition::EntityScores { target, scores } => self.entity_scores(*target, scores),
            Condition::DamageSourceProperties(predicate) => {
                self.damage_source_properties(predicate.as_deref())
            }
            Condition::WeatherCheck {
                raining,
                thundering,
            } => weather_check(*raining, *thundering, world),
            Condition::TimeCheck(time) => self.time_check(time),
            Condition::IntValueCheck(check) => self.value_check(check, Self::read_int),
            Condition::FloatValueCheck(check) => self.value_check(check, Self::read_float),
            Condition::EnchantmentActiveCheck { active } => {
                context.enchantment_active == Some(*active)
            }
            Condition::EnvironmentAttributeCheck(check) => {
                attribute_matches(check, world, context.origin)
            }
        }
    }

    pub fn read_int(&mut self, node: &IntProvider) -> i32 {
        self.int(node).unwrap_or(0)
    }

    pub fn read_float(&mut self, node: &FloatProvider) -> f32 {
        self.float(node)
            .filter(|value| value.is_finite())
            .unwrap_or(0.0)
    }

    fn entity_scores(&mut self, target: ContextParam, scores: &[ObjectiveTest]) -> bool {
        let inputs = self.inputs;
        let Some(entity) = inputs.context.entity(target) else {
            return false;
        };
        scores.iter().all(|score| {
            inputs
                .world
                .score(ScoreHolder::Entity(entity), &score.objective)
                .is_some_and(|value| score.range.contains(value, |bound| self.read_int(bound)))
        })
    }

    fn damage_source_properties(&mut self, predicate: Option<&BakedDamageSourcePredicate>) -> bool {
        let LootInputs {
            named,
            context,
            world,
        } = self.inputs;
        let (Some(source), Some(origin)) = (context.damage_source, context.origin) else {
            return false;
        };
        let Some(predicate) = predicate else {
            return true;
        };
        named.smoke.as_ref().is_ok_and(|smoke| {
            let tables = PredicateTables::new(smoke, &named.items);
            predicate.matches(world, Some(origin), Some(source), tables, self.scratch)
        })
    }

    fn time_check(&mut self, time: &TimeCheck) -> bool {
        let ticks = time
            .clock
            .and_then(|clock| self.inputs.world.total_ticks(clock))
            .unwrap_or(0);
        let ticks = time
            .period
            .map_or(ticks, |period| ticks.wrapping_rem(period.get()));
        let low = ticks as i32;
        time.value.contains(low, |bound| self.read_int(bound))
    }

    fn value_check<P, V: PartialOrd + Copy>(
        &mut self,
        check: &ValueCheck<P>,
        read: impl Fn(&mut Self, &P) -> V,
    ) -> bool {
        if check.test.is_unbounded() {
            return true;
        }
        let value = read(self, &check.value);
        check.test.contains(value, |bound| read(self, bound))
    }

    fn int(&mut self, node: &IntProvider) -> Option<i32> {
        match node {
            IntProvider::Fault => None,
            IntProvider::Constant(value) => Some(*value),
            IntProvider::Named { index, .. } => {
                let named = self.inputs.named;
                self.int(&named.ints.get(*index)?.node)
            }
            IntProvider::Unary(IntUnary::Abs, input) => self.int(input)?.checked_abs(),
            IntProvider::Unary(IntUnary::Negate, input) => self.int(input)?.checked_neg(),
            IntProvider::FromFloat(input) => from_float(self.float(input)?),
            IntProvider::Binary(op, left, right) => {
                let a = self.int(left)?;
                let b = self.int(right)?;
                int_binary(*op, a, b)
            }
            IntProvider::Pow(base, exponent) => {
                let a = self.int(base)?;
                let b = self.int(exponent)?;
                int_pow(a, b)
            }
            IntProvider::Uniform(min, max) => {
                let a = self.int(min)?;
                let b = self.int(max)?;
                between(self.random, a, b)
            }
            IntProvider::Aggregate(op, inputs) => self.int_aggregate(*op, inputs),
            IntProvider::Conditional {
                condition,
                on_true,
                on_false,
            } => {
                let selected = self.conditional(condition, on_true, on_false);
                self.int(selected)
            }
            IntProvider::Dispatcher { cases, default } => {
                let selected = self.dispatch(cases, default);
                self.int(selected)
            }
            IntProvider::WeightedList { total, entries } => {
                let selected = self.weighted(*total, entries)?;
                self.int(selected)
            }
            IntProvider::Environment(read) => Some(self.environment_int(read)),
            IntProvider::Storage {
                storage,
                path,
                fallback,
            } => match self
                .inputs
                .world
                .storage_number(storage.as_location(), path)
            {
                Some(number) => Some(number.to_i32()),
                None => self.int(fallback),
            },
            IntProvider::Binomial(n, p) => {
                let trials = self.int(n)?;
                let chance = self.float(p)?;
                chance
                    .is_finite()
                    .then(|| binomial(self.random, trials, chance))
            }
            IntProvider::Score {
                target,
                objective,
                fallback,
            } => match self.score(target, objective) {
                Some(score) => Some(score),
                None => self.int(fallback),
            },
        }
    }

    fn float(&mut self, node: &FloatProvider) -> Option<f32> {
        match node {
            FloatProvider::Fault => None,
            FloatProvider::Constant(value) => Some(*value),
            FloatProvider::Named { index, .. } => {
                let named = self.inputs.named;
                self.float(&named.floats.get(*index)?.node)
            }
            FloatProvider::Unary(op, input) => self.float(input).map(|a| float_unary(*op, a)),
            FloatProvider::FromInt(input) => self.int(input).map(|a| a as f32),
            FloatProvider::Mod(left, right) => {
                let b = self.float(right)?;
                if b == 0.0 {
                    return Some(f32::NAN);
                }
                Some(self.float(left)? % b)
            }
            FloatProvider::Binary(op, left, right) => {
                let a = self.float(left)?;
                let b = self.float(right)?;
                Some(match op {
                    FloatBinary::Sub => a - b,
                    FloatBinary::Div => a / b,
                })
            }
            FloatProvider::Pow(base, exponent) => {
                let a = self.float(base)?;
                let b = self.float(exponent)?;
                Some(if a == 0.0 && b == 0.0 {
                    f32::NAN
                } else {
                    pow_f32(a, b)
                })
            }
            FloatProvider::Uniform(min, max) => {
                let a = self.float(min)?;
                let b = self.float(max)?;
                Some(if a >= b {
                    a
                } else {
                    self.random.next_f32() * (b - a) + a
                })
            }
            FloatProvider::Aggregate(op, inputs) => self.float_aggregate(*op, inputs),
            FloatProvider::Conditional {
                condition,
                on_true,
                on_false,
            } => {
                let selected = self.conditional(condition, on_true, on_false);
                self.float(selected)
            }
            FloatProvider::Dispatcher { cases, default } => {
                let selected = self.dispatch(cases, default);
                self.float(selected)
            }
            FloatProvider::WeightedList { total, entries } => {
                let selected = self.weighted(*total, entries)?;
                self.float(selected)
            }
            FloatProvider::Environment(read) => Some(self.environment_float(read)),
            FloatProvider::Storage {
                storage,
                path,
                fallback,
            } => match self
                .inputs
                .world
                .storage_number(storage.as_location(), path)
            {
                Some(number) => Some(number.to_f32()),
                None => self.float(fallback),
            },
            FloatProvider::EnchantmentLevel(amount) => {
                Some(amount.calculate(self.inputs.context.enchantment_level.unwrap_or(0)))
            }
        }
    }

    fn int_aggregate(&mut self, op: IntAggregate, inputs: &[IntProvider]) -> Option<i32> {
        let mut sum: i64 = 0;
        let mut product: i64 = 1;
        let mut min = i32::MAX;
        let mut max = i32::MIN;
        for input in inputs {
            let value = self.int(input)?;
            sum = sum.saturating_add(i64::from(value));
            product = product.wrapping_mul(i64::from(value));
            min = min.min(value);
            max = max.max(value);
        }
        match op {
            IntAggregate::Add => i32::try_from(sum).ok(),
            IntAggregate::Mul => i32::try_from(product).ok(),
            IntAggregate::Min => Some(min),
            IntAggregate::Max => Some(max),
            IntAggregate::Avg => {
                let count = i64::try_from(inputs.len())
                    .ok()
                    .filter(|&count| count > 0)?;
                i32::try_from(sum / count).ok()
            }
        }
    }

    fn float_aggregate(&mut self, op: FloatAggregate, inputs: &[FloatProvider]) -> Option<f32> {
        let mut value = match op {
            FloatAggregate::Add | FloatAggregate::Avg | FloatAggregate::Length => 0.0,
            FloatAggregate::Mul => 1.0,
            FloatAggregate::Min => f32::MAX,
            FloatAggregate::Max => -f32::MAX,
        };
        for input in inputs {
            let v = self.float(input)?;
            value = match op {
                FloatAggregate::Add | FloatAggregate::Avg => value + v,
                FloatAggregate::Mul => value * v,
                FloatAggregate::Min => min_f32(value, v),
                FloatAggregate::Max => max_f32(value, v),
                FloatAggregate::Length => value + v * v,
            };
        }
        Some(match op {
            FloatAggregate::Avg => value / inputs.len() as f32,
            FloatAggregate::Length => value.sqrt(),
            FloatAggregate::Add
            | FloatAggregate::Mul
            | FloatAggregate::Min
            | FloatAggregate::Max => value,
        })
    }

    fn conditional<'n, N>(
        &mut self,
        condition: &Condition,
        on_true: &'n N,
        on_false: &'n N,
    ) -> &'n N {
        if self.test(condition) {
            on_true
        } else {
            on_false
        }
    }

    fn dispatch<'n, N>(&mut self, cases: &'n [DispatchCase<N>], default: &'n N) -> &'n N {
        cases
            .iter()
            .find(|case| self.test(&case.condition))
            .map_or(default, |case| &case.value)
    }

    fn weighted<'n, N>(&mut self, total: i32, entries: &'n [WeightedEntry<N>]) -> Option<&'n N> {
        let mut k = bounded(self.random, i64::from(total))?;
        entries
            .iter()
            .find(|entry| {
                k -= entry.weight;
                k < 0
            })
            .map(|entry| &entry.data)
    }

    fn environment_int(&self, read: &EnvironmentRead<i32>) -> i32 {
        match self.environment_value(read) {
            Some(AttributeValue::Plain(PlainValue::Integer(value))) => value,
            _ => read.default,
        }
    }

    fn environment_float(&self, read: &EnvironmentRead<EnvironmentNumber>) -> f32 {
        match (self.environment_value(read), read.default) {
            (
                Some(AttributeValue::Plain(PlainValue::Integer(value))),
                EnvironmentNumber::Int(_),
            ) => value as f32,
            (
                Some(AttributeValue::Plain(PlainValue::Float(value))),
                EnvironmentNumber::Float(_),
            ) => value,
            (_, EnvironmentNumber::Int(default)) => default as f32,
            (_, EnvironmentNumber::Float(default)) => default,
        }
    }

    fn environment_value<T>(&self, read: &EnvironmentRead<T>) -> Option<AttributeValue> {
        environment_value(
            self.inputs.world,
            self.inputs.context.origin,
            read.attribute,
            read.positional,
        )
    }

    fn score(&self, target: &ScoreTarget, objective: &str) -> Option<i32> {
        let holder = match target {
            ScoreTarget::Entity(param) => ScoreHolder::Entity(self.inputs.context.entity(*param)?),
            ScoreTarget::Name(name) => ScoreHolder::Name(name),
        };
        self.inputs.world.score(holder, objective)
    }
}

fn weather_check<W: WeatherView>(
    raining: Option<bool>,
    thundering: Option<bool>,
    world: &W,
) -> bool {
    let weather = world.weather().unwrap_or_default();
    raining.is_none_or(|raining| raining == weather.rains())
        && thundering.is_none_or(|thundering| thundering == weather.thunders())
}

fn from_float(a: f32) -> Option<i32> {
    let truncated = a.trunc();
    (a.is_finite() && (-2_147_483_648.0..2_147_483_648.0).contains(&truncated))
        .then_some(truncated as i32)
}

fn int_binary(op: IntBinary, a: i32, b: i32) -> Option<i32> {
    match op {
        IntBinary::Sub => a.checked_sub(b),
        IntBinary::Mod => (b != 0).then(|| a.wrapping_rem(b)),
        IntBinary::FloorMod => {
            NonZeroI32::new(b).map(|divisor| Divisor::<NonZeroI32>::new(divisor).floor_mod(a))
        }
        IntBinary::Div => (b != 0).then(|| a.wrapping_div(b)),
        IntBinary::FloorDiv => Divisor::<NonZeroI32>::new(NonZeroI32::new(b)?).checked_floor_div(a),
    }
}

fn int_pow(a: i32, b: i32) -> Option<i32> {
    if a == 0 && b == 0 {
        return None;
    }
    a.checked_pow(u32::try_from(b).ok()?)
}

fn float_unary(op: FloatUnary, a: f32) -> f32 {
    match op {
        FloatUnary::Abs => a.abs(),
        FloatUnary::Negate => -a,
        FloatUnary::Floor => a.floor(),
        FloatUnary::Ceil => a.ceil() as i32 as f32,
        FloatUnary::Round => (f64::from(a) + 0.5).floor() as i32 as f32,
        FloatUnary::Truncate => {
            if a > 0.0 {
                a.floor()
            } else {
                a.ceil()
            }
        }
        FloatUnary::Sqrt => a.sqrt(),
        FloatUnary::Sin => Sine::Nearest.sin(f64::from(a)),
        FloatUnary::Cos => Sine::Nearest.cos(f64::from(a)),
    }
}

pub fn bounded<R: Random>(random: &mut R, bound: i64) -> Option<i32> {
    let bound = i32::try_from(bound).ok().filter(|&bound| bound >= 1)?;
    let value = random.next_u32_bound(bound.cast_unsigned());
    i32::try_from(value).ok()
}

pub fn between<R: Random>(random: &mut R, low: i32, high: i32) -> Option<i32> {
    if low >= high {
        return Some(low);
    }
    let offset = bounded(random, i64::from(high) - i64::from(low) + 1)?;
    low.checked_add(offset)
}

pub fn binomial<R: Random>(random: &mut R, trials: i32, chance: f32) -> i32 {
    (0..trials)
        .map(|_| i32::from(random.next_f32() < chance))
        .sum()
}

fn attribute_matches<W: EnvironmentView>(
    check: &AttributeCheck,
    world: &W,
    origin: Option<DVec3>,
) -> bool {
    let read = environment_value(world, origin, check.attribute(), check.positional());
    check.matches_value(read.as_ref())
}

fn environment_value<W: EnvironmentView>(
    world: &W,
    origin: Option<DVec3>,
    attribute: EnvironmentAttribute,
    positional: bool,
) -> Option<AttributeValue> {
    if positional {
        origin.and_then(|origin| world.environment_value(attribute, Some(origin)))
    } else {
        world.environment_value(attribute, None)
    }
}
