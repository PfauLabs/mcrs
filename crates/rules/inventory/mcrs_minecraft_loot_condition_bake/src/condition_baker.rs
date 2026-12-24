use core::borrow::Borrow;
use core::fmt;
use core::mem;
use core::num::NonZeroI64;

use glam::DVec3;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_data_value::DataValueRef;
use mcrs_minecraft_enchantment::level_based_value::LevelBasedValue;
use mcrs_minecraft_enchantment_file::EnchantmentFile;
use mcrs_minecraft_enchantment_key::registry_keys::Enchantment;
use mcrs_minecraft_environment_key::registry_keys::WorldClock;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_equipment::SlotGroup;
use mcrs_minecraft_item_predicate::BakedItemPredicate;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_location_predicate::{
    BakedBlockPredicate, BakedLocationPredicate, LocationPredicate, SmokeTable,
};
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_loot::registry_keys::{ContextFloatProvider, ContextIntProvider, LootCondition};
use mcrs_minecraft_loot_condition::{
    Condition, ContextParam, ContextParams, DispatchCase, EnchantedBonus, FloatAggregate,
    FloatBinary, FloatProvider, FloatUnary, IntAggregate, IntBinary, IntProvider, IntUnary,
    NamedEntries, NumberRange, ObjectiveTest, ScoreTarget, TimeCheck, ValueCheck, WeightedEntry,
};
use mcrs_minecraft_loot_condition_file::{
    ConditionFile, ConditionShape, DispatchCaseFile, DistributionFile, EntityTarget,
    FloatProviderFile, IntProviderFile, KeyedFile, ProviderForm, RangeFile, ScoreTargetFile,
    SetFile, TagName, TypedFloat, TypedInt, TypedScoreTarget,
};
use mcrs_minecraft_predicate::{
    BakedEntityPredicate, DamageSourcePredicate, EntityPredicate, PredicateIssue,
};
use mcrs_minecraft_registries::{Named, Registries, Registry, Resolve};
use mcrs_minecraft_resource::{
    Registered, RegistryValue, ResourceLocation, ResourceLocationBuf, TagKey,
};
use mcrs_minecraft_resource_id::Id;

use crate::condition_problem::{ConditionProblem, ConditionRejection};
use crate::dependency::Dependency;
use crate::loot_registries_missing::LootRegistriesMissing;
use crate::member_kind::MemberKind;

pub(crate) const CHAIN_LIMIT: usize = 64;

pub struct ConditionBaker<'a> {
    definitions: &'a BlockDefinitions,
    registries: &'a Registries,
    predicates: &'a Registry<ConditionFile>,
    int_providers: &'a Registry<IntProviderFile>,
    float_providers: &'a Registry<FloatProviderFile>,
    names: &'a RegistryNames<'a>,
    smoke: Option<PredicateIssue>,
    report: BakeReport,
    chain: Vec<String>,
    scope: ProviderScope,
    named: NamedSource<'a>,
}

#[derive(Debug)]
enum NamedSource<'a> {
    Baked(&'a NamedEntries),
    Recording(Vec<Dependency>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BakeReport {
    pub problems: Vec<ConditionProblem>,
    pub longest_chain: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProviderScope {
    Outside,
    Inside,
}

impl<'a> ConditionBaker<'a> {
    pub fn new(
        definitions: &'a BlockDefinitions,
        registries: &'a Registries,
        names: &'a RegistryNames<'a>,
        entries: &'a NamedEntries,
    ) -> Result<Self, LootRegistriesMissing> {
        let smoke = entries.smoke.as_ref().err().cloned();
        let named = NamedSource::Baked(entries);
        Self::with_named(definitions, registries, names, smoke, named)
    }

    pub(crate) fn recording(
        definitions: &'a BlockDefinitions,
        registries: &'a Registries,
        names: &'a RegistryNames<'a>,
        smoke: Result<&SmokeTable, &PredicateIssue>,
    ) -> Result<Self, LootRegistriesMissing> {
        let smoke = smoke.err().cloned();
        let named = NamedSource::Recording(Vec::new());
        Self::with_named(definitions, registries, names, smoke, named)
    }

    fn with_named(
        definitions: &'a BlockDefinitions,
        registries: &'a Registries,
        names: &'a RegistryNames<'a>,
        smoke: Option<PredicateIssue>,
        named: NamedSource<'a>,
    ) -> Result<Self, LootRegistriesMissing> {
        Ok(Self {
            definitions,
            registries,
            predicates: LootRegistriesMissing::require::<ConditionFile>(registries)?,
            int_providers: LootRegistriesMissing::require::<IntProviderFile>(registries)?,
            float_providers: LootRegistriesMissing::require::<FloatProviderFile>(registries)?,
            names,
            smoke,
            report: BakeReport::default(),
            chain: Vec::new(),
            scope: ProviderScope::Outside,
            named,
        })
    }

    fn finish<T>(&mut self, value: T) -> Reported<T> {
        Reported {
            value,
            report: mem::take(&mut self.report),
        }
    }

    pub(crate) fn take_dependencies(&mut self) -> Vec<Dependency> {
        match &mut self.named {
            NamedSource::Recording(dependencies) => mem::take(dependencies),
            NamedSource::Baked(_) => Vec::new(),
        }
    }

    pub fn condition<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        file: &ConditionFile<K>,
    ) -> Reported<Condition> {
        let test = self.test(file);
        self.finish(test)
    }

    pub fn validate<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        file: &ConditionFile<K>,
        key_set: ContextKeySet,
    ) -> Result<(), ConditionRejection> {
        let Reported { value, report } = self.condition(file);
        if let Some(problem) = report.problems.into_iter().next() {
            return Err(ConditionRejection::Unresolved(problem));
        }
        value
            .reads()
            .check(key_set)
            .map_err(ConditionRejection::NotAllowed)
    }

    fn test<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        file: &ConditionFile<K>,
    ) -> Condition {
        match &*file.0 {
            ConditionShape::Key(key) => self.predicate(key.borrow()),
            ConditionShape::Inverted { term } => Condition::Inverted(Box::new(self.test(term))),
            ConditionShape::AnyOf { terms } => {
                self.terms(terms).map_or(Condition::Never, Condition::AnyOf)
            }
            ConditionShape::AllOf { terms } => {
                self.terms(terms).map_or(Condition::Never, Condition::AllOf)
            }
            ConditionShape::SurvivesExplosion => Condition::SurvivesExplosion,
            ConditionShape::RandomChance { chance } => {
                Condition::RandomChance(self.condition_float("chance", chance))
            }
            ConditionShape::TableBonus {
                enchantment,
                chances,
            } => Condition::TableBonus {
                enchantment: self.enchantment(enchantment.as_location()),
                chances: chances.0.clone().into_boxed_slice(),
            },
            ConditionShape::MatchBlock(predicate) => self.match_block(predicate.as_ref()),
            ConditionShape::MatchTool { predicate } => {
                match predicate
                    .as_ref()
                    .map(|predicate| self.tool_predicate(predicate.as_ref()))
                {
                    None => Condition::MatchTool(None),
                    Some(None) => Condition::Never,
                    Some(Some(predicate)) => Condition::MatchTool(Some(Box::new(predicate))),
                }
            }
            ConditionShape::LocationCheck {
                offset_x,
                offset_y,
                offset_z,
                predicate,
            } => {
                let offset =
                    [offset_x, offset_y, offset_z].map(|offset| f64::from(offset.unwrap_or(0)));
                match predicate
                    .as_ref()
                    .map(|predicate| self.location_predicate(predicate))
                {
                    Some(None) => Condition::Never,
                    predicate => Condition::LocationCheck {
                        offset: DVec3::from_array(offset),
                        predicate: predicate.flatten().map(Box::new),
                    },
                }
            }
            ConditionShape::EntityProperties { entity, predicate } => {
                self.entity_properties(*entity, predicate.as_deref())
            }
            ConditionShape::RandomChanceWithEnchantedBonus {
                enchantment,
                unenchanted_chance,
                enchanted_chance,
            } => self.enchanted_bonus(
                enchantment.as_location(),
                *unenchanted_chance,
                enchanted_chance,
            ),
            ConditionShape::KilledByPlayer => Condition::KilledByPlayer,
            ConditionShape::EntityScores { entity, scores } => self.entity_scores(*entity, scores),
            ConditionShape::DamageSourceProperties { predicate } => self
                .damage_source_properties(predicate.as_deref())
                .unwrap_or(Condition::Never),
            ConditionShape::WeatherCheck {
                raining,
                thundering,
            } => Condition::WeatherCheck {
                raining: *raining,
                thundering: *thundering,
            },
            ConditionShape::TimeCheck {
                clock,
                period,
                value,
            } => self.time_check(clock, *period, value),
            ConditionShape::IntValueCheck { value, test } => self.int_value_check(value, test),
            ConditionShape::FloatValueCheck { value, test } => self.float_value_check(value, test),
            ConditionShape::EnchantmentActiveCheck { active } => {
                Condition::EnchantmentActiveCheck { active: *active }
            }
            ConditionShape::EnvironmentAttributeCheck(check) => {
                Condition::EnvironmentAttributeCheck(Box::new(check.clone()))
            }
        }
    }

    fn terms<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        terms: &SetFile<ConditionFile<K>, K>,
    ) -> Option<Box<[Condition]>> {
        match terms {
            SetFile::Tag(tag) => {
                let members =
                    self.tag_members::<LootCondition, K>(tag, ConditionProblem::UnknownPredicate)?;
                Some(members.into_iter().map(|key| self.predicate(key)).collect())
            }
            SetFile::Many(terms) => Some(terms.iter().map(|term| self.test(term)).collect()),
            SetFile::One(term) => Some(Box::new([self.test(term)])),
        }
    }

    fn predicate(&mut self, key: &ResourceLocationBuf) -> Condition {
        let registry = self.predicates;
        self.named(key, registry, MemberKind::Predicate, |index, reads| {
            Condition::Named { index, reads }
        })
        .unwrap_or(Condition::Never)
    }

    fn match_block(&mut self, saved: DataValueRef<'_>) -> Condition {
        let baked = BakedBlockPredicate::read(saved, self.names, self.registries, self.definitions);
        let Some(predicate) = self.baked(baked) else {
            return Condition::Never;
        };
        let reads = if predicate.reads_block_entity() {
            ContextParams::of(&[ContextParam::BlockState, ContextParam::BlockEntity])
        } else {
            ContextParams::of(&[ContextParam::BlockState])
        };
        Condition::MatchBlock {
            predicate: Box::new(predicate),
            reads,
        }
    }

    pub fn item_predicate(
        &mut self,
        saved: DataValueRef<'_>,
    ) -> Reported<Option<BakedItemPredicate>> {
        let predicate = self.tool_predicate(saved);
        self.finish(predicate)
    }

    fn tool_predicate(&mut self, saved: DataValueRef<'_>) -> Option<BakedItemPredicate> {
        let baked = BakedItemPredicate::read(saved, self.names, self.registries);
        self.baked(baked)
    }

    fn location_predicate(
        &mut self,
        named: &LocationPredicate<Named>,
    ) -> Option<BakedLocationPredicate> {
        self.needs_smoke()?;
        let predicate = self.resolved::<LocationPredicate>(Some("predicate"), named)?;
        let baked =
            BakedLocationPredicate::bake(&predicate, self.names, self.registries, self.definitions);
        self.baked(baked)
    }

    fn entity_properties(
        &mut self,
        entity: EntityTarget,
        predicate: Option<&EntityPredicate<Named>>,
    ) -> Condition {
        match predicate.map(|predicate| self.entity_predicate(predicate)) {
            Some(None) => Condition::Never,
            predicate => Condition::EntityProperties {
                target: context_param(entity),
                predicate: predicate.flatten().map(Box::new),
            },
        }
    }

    fn entity_predicate(&mut self, named: &EntityPredicate<Named>) -> Option<BakedEntityPredicate> {
        self.needs_smoke()?;
        let predicate = self.resolved::<EntityPredicate>(Some("predicate"), named)?;
        let baked = predicate.bake(self.registries, self.definitions, self.names);
        self.baked(baked)
    }

    fn needs_smoke(&mut self) -> Option<()> {
        match &self.smoke {
            None => Some(()),
            Some(issue) => {
                self.report
                    .problems
                    .push(ConditionProblem::Predicate(issue.clone()));
                None
            }
        }
    }

    fn resolved<T: Resolve>(&mut self, field: Option<&str>, named: &T::Named) -> Option<T>
    where
        T::Named: Clone,
    {
        match T::resolve(named.clone(), self.registries) {
            Ok(resolved) => Some(resolved),
            Err(error) => {
                let path = match (field, error.path()) {
                    (Some(field), Some(path)) => format!("{field}.{path}"),
                    (Some(field), None) => field.to_owned(),
                    (None, path) => path.unwrap_or_default().to_owned(),
                };
                self.report.problems.push(ConditionProblem::Unresolved {
                    path,
                    message: error.message().to_owned(),
                });
                None
            }
        }
    }

    fn baked<B>(&mut self, baked: Result<B, impl Into<PredicateIssue>>) -> Option<B> {
        baked
            .map_err(|issue| {
                self.report
                    .problems
                    .push(ConditionProblem::Predicate(issue.into()));
            })
            .ok()
    }

    fn enchantment(&mut self, name: ResourceLocation<'_>) -> Option<Id<Enchantment>> {
        let id = self.lookup::<Enchantment>(name);
        if id.is_none() {
            self.report
                .problems
                .push(ConditionProblem::UnknownEnchantment(name.to_string()));
        }
        id
    }

    pub fn enchantment_slots(&self, enchantment: Option<Id<Enchantment>>) -> Box<[EquipmentSlot]> {
        enchantment
            .and_then(|id| self.registries.registry::<EnchantmentFile>()?.get(id))
            .map(|file| SlotGroup::matched_slots(&file.slots).collect())
            .unwrap_or_default()
    }

    fn lookup<R: Registered>(&self, name: ResourceLocation<'_>) -> Option<Id<R>> {
        self.registries.entries::<R>()?.by_name(name)
    }

    fn enchanted_bonus(
        &mut self,
        enchantment: ResourceLocation<'_>,
        unenchanted_chance: f32,
        enchanted_chance: &LevelBasedValue,
    ) -> Condition {
        let enchantment = self.enchantment(enchantment);
        let slots = self.enchantment_slots(enchantment);
        Condition::EnchantedBonus(Box::new(EnchantedBonus {
            enchantment,
            slots,
            unenchanted_chance,
            enchanted_chance: enchanted_chance.clone(),
        }))
    }

    fn entity_scores<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        entity: EntityTarget,
        scores: &KeyedFile<String, RangeFile<IntProviderFile<K>>>,
    ) -> Condition {
        Condition::EntityScores {
            target: context_param(entity),
            scores: scores
                .0
                .iter()
                .map(|score| ObjectiveTest {
                    objective: score.key.as_str().into(),
                    range: self.int_range(&format!("scores.{}", score.key), &score.value),
                })
                .collect(),
        }
    }

    fn damage_source_properties(
        &mut self,
        predicate: Option<&DamageSourcePredicate<Named>>,
    ) -> Option<Condition> {
        let Some(named) = predicate else {
            return Some(Condition::DamageSourceProperties(None));
        };
        self.needs_smoke()?;
        let predicate = self.resolved::<DamageSourcePredicate>(Some("predicate"), named)?;
        let baked = predicate.bake(self.registries, self.definitions, self.names);
        let baked = self.baked(baked)?;
        Some(Condition::DamageSourceProperties(Some(Box::new(baked))))
    }

    fn time_check<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        clock: &ResourceLocationBuf,
        period: Option<NonZeroI64>,
        value: &RangeFile<IntProviderFile<K>>,
    ) -> Condition {
        let id = self.lookup::<WorldClock>(clock.as_location());
        if id.is_none() {
            self.report
                .problems
                .push(ConditionProblem::UnknownClock(clock.to_string()));
        }
        Condition::TimeCheck(Box::new(TimeCheck {
            clock: id,
            period,
            value: self.int_range("value", value),
        }))
    }

    fn int_value_check<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        value: &IntProviderFile<K>,
        test: &RangeFile<IntProviderFile<K>>,
    ) -> Condition {
        Condition::IntValueCheck(Box::new(ValueCheck {
            value: self.condition_int("value", value),
            test: self.int_range("test", test),
        }))
    }

    fn float_value_check<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        value: &FloatProviderFile<K>,
        test: &RangeFile<FloatProviderFile<K>>,
    ) -> Condition {
        Condition::FloatValueCheck(Box::new(ValueCheck {
            value: self.condition_float("value", value),
            test: self.float_range("test", test),
        }))
    }

    fn int_range<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        part: &str,
        range: &RangeFile<IntProviderFile<K>>,
    ) -> NumberRange<IntProvider> {
        match range {
            RangeFile::Point(point) => NumberRange::Point(self.condition_int(part, point)),
            RangeFile::Bounds { min, max } => NumberRange::Bounds {
                min: min
                    .as_ref()
                    .map(|min| self.condition_int(&format!("{part}.min"), min)),
                max: max
                    .as_ref()
                    .map(|max| self.condition_int(&format!("{part}.max"), max)),
            },
        }
    }

    fn float_range<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        part: &str,
        range: &RangeFile<FloatProviderFile<K>>,
    ) -> NumberRange<FloatProvider> {
        match range {
            RangeFile::Point(point) => NumberRange::Point(self.condition_float(part, point)),
            RangeFile::Bounds { min, max } => NumberRange::Bounds {
                min: min
                    .as_ref()
                    .map(|min| self.condition_float(&format!("{part}.min"), min)),
                max: max
                    .as_ref()
                    .map(|max| self.condition_float(&format!("{part}.max"), max)),
            },
        }
    }

    pub fn int_provider(&mut self, file: &IntProviderFile) -> Reported<IntProvider> {
        let node = self.in_scope(|baker| baker.int_node(file));
        self.finish(node)
    }

    pub fn float_provider(&mut self, file: &FloatProviderFile) -> Reported<FloatProvider> {
        let node = self.in_scope(|baker| baker.float_node(file));
        self.finish(node)
    }

    fn condition_int<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        part: &str,
        file: &IntProviderFile<K>,
    ) -> IntProvider {
        match self.scope {
            ProviderScope::Inside => *self.int_at(part, file),
            ProviderScope::Outside => self.in_scope(|baker| baker.int_node(file)),
        }
    }

    fn condition_float<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        part: &str,
        file: &FloatProviderFile<K>,
    ) -> FloatProvider {
        match self.scope {
            ProviderScope::Inside => *self.float_at(part, file),
            ProviderScope::Outside => self.in_scope(|baker| baker.float_node(file)),
        }
    }

    fn in_scope<N>(&mut self, bake: impl FnOnce(&mut Self) -> N) -> N {
        let scope = mem::replace(&mut self.scope, ProviderScope::Inside);
        let baked = bake(self);
        self.scope = scope;
        baked
    }

    fn int_node<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        file: &IntProviderFile<K>,
    ) -> IntProvider {
        match &file.0 {
            ProviderForm::Constant(value) => IntProvider::Constant(*value),
            ProviderForm::Key(key) => self.named_int(key.borrow()),
            ProviderForm::Inline(typed) => self.typed_int(typed),
        }
    }

    fn float_node<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        file: &FloatProviderFile<K>,
    ) -> FloatProvider {
        match &file.0 {
            ProviderForm::Constant(value) => FloatProvider::Constant(*value),
            ProviderForm::Key(key) => self.named_float(key.borrow()),
            ProviderForm::Inline(typed) => self.typed_float(typed),
        }
    }

    fn named_int(&mut self, key: &ResourceLocationBuf) -> IntProvider {
        let registry = self.int_providers;
        self.named(key, registry, MemberKind::IntProvider, |index, reads| {
            IntProvider::Named { index, reads }
        })
        .unwrap_or(IntProvider::Fault)
    }

    fn named_float(&mut self, key: &ResourceLocationBuf) -> FloatProvider {
        let registry = self.float_providers;
        self.named(key, registry, MemberKind::FloatProvider, |index, reads| {
            FloatProvider::Named { index, reads }
        })
        .unwrap_or(FloatProvider::Fault)
    }

    fn int_at<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        part: &str,
        file: &IntProviderFile<K>,
    ) -> Box<IntProvider> {
        Box::new(match &file.0 {
            ProviderForm::Key(key) => self.named_int(key.borrow()),
            ProviderForm::Constant(_) | ProviderForm::Inline(_) => self
                .step(part, |baker| baker.int_node(file))
                .unwrap_or(IntProvider::Fault),
        })
    }

    fn float_at<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        part: &str,
        file: &FloatProviderFile<K>,
    ) -> Box<FloatProvider> {
        Box::new(match &file.0 {
            ProviderForm::Key(key) => self.named_float(key.borrow()),
            ProviderForm::Constant(_) | ProviderForm::Inline(_) => self
                .step(part, |baker| baker.float_node(file))
                .unwrap_or(FloatProvider::Fault),
        })
    }

    fn int_or_zero<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        part: &str,
        file: Option<&IntProviderFile<K>>,
    ) -> Box<IntProvider> {
        file.map_or_else(
            || Box::new(IntProvider::Constant(0)),
            |file| self.int_at(part, file),
        )
    }

    fn float_or_zero<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        part: &str,
        file: Option<&FloatProviderFile<K>>,
    ) -> Box<FloatProvider> {
        file.map_or_else(
            || Box::new(FloatProvider::Constant(0.0)),
            |file| self.float_at(part, file),
        )
    }

    fn typed_int<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        typed: &TypedInt<K>,
    ) -> IntProvider {
        let binary = |baker: &mut Self, op, left, right| {
            IntProvider::Binary(op, baker.int_at("left", left), baker.int_at("right", right))
        };
        match typed {
            TypedInt::Constant { value } => IntProvider::Constant(value.0),
            TypedInt::Abs { input } => {
                IntProvider::Unary(IntUnary::Abs, self.int_at("input", input))
            }
            TypedInt::Negate { input } => {
                IntProvider::Unary(IntUnary::Negate, self.int_at("input", input))
            }
            TypedInt::FromFloat { input } => IntProvider::FromFloat(self.float_at("input", input)),
            TypedInt::Sub { left, right } => binary(self, IntBinary::Sub, left, right),
            TypedInt::Mod { left, right } => binary(self, IntBinary::Mod, left, right),
            TypedInt::FloorMod { left, right } => binary(self, IntBinary::FloorMod, left, right),
            TypedInt::Div { left, right } => binary(self, IntBinary::Div, left, right),
            TypedInt::FloorDiv { left, right } => binary(self, IntBinary::FloorDiv, left, right),
            TypedInt::Pow { base, exponent } => {
                IntProvider::Pow(self.int_at("base", base), self.int_at("exponent", exponent))
            }
            TypedInt::Uniform { min, max } => {
                IntProvider::Uniform(self.int_at("min", min), self.int_at("max", max))
            }
            TypedInt::Add { inputs } => self.int_aggregate(IntAggregate::Add, inputs),
            TypedInt::Mul { inputs } => self.int_aggregate(IntAggregate::Mul, inputs),
            TypedInt::Min { inputs } => self.int_aggregate(IntAggregate::Min, inputs),
            TypedInt::Max { inputs } => self.int_aggregate(IntAggregate::Max, inputs),
            TypedInt::Avg { inputs } => self.int_aggregate(IntAggregate::Avg, inputs),
            TypedInt::Conditional {
                condition,
                on_true,
                on_false,
            } => IntProvider::Conditional {
                condition: Box::new(self.test(condition)),
                on_true: self.int_at("on_true", on_true),
                on_false: self.int_or_zero("on_false", on_false.as_ref()),
            },
            TypedInt::NumberDispatcher { cases, default } => IntProvider::Dispatcher {
                cases: self.cases(cases, Self::int_at),
                default: self.int_or_zero("default", default.as_ref()),
            },
            TypedInt::WeightedList { distribution } => IntProvider::WeightedList {
                total: distribution.total,
                entries: self.weighted(distribution, Self::int_at),
            },
            TypedInt::EnvironmentAttribute { attribute } => IntProvider::Environment(*attribute),
            TypedInt::Storage {
                storage,
                path,
                fallback,
            } => IntProvider::Storage {
                storage: storage.clone(),
                path: path.parsed().clone(),
                fallback: self.int_or_zero("fallback", fallback.as_ref()),
            },
            TypedInt::Binomial { n, p } => {
                IntProvider::Binomial(self.int_at("n", n), self.float_at("p", p))
            }
            TypedInt::Score {
                target,
                score,
                fallback,
            } => IntProvider::Score {
                target: score_target(target),
                objective: score.as_str().into(),
                fallback: self.int_or_zero("fallback", fallback.as_ref()),
            },
        }
    }

    fn typed_float<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        typed: &TypedFloat<K>,
    ) -> FloatProvider {
        let unary =
            |baker: &mut Self, op, input| FloatProvider::Unary(op, baker.float_at("input", input));
        let binary = |baker: &mut Self, op, left, right| {
            FloatProvider::Binary(
                op,
                baker.float_at("left", left),
                baker.float_at("right", right),
            )
        };
        match typed {
            TypedFloat::Constant { value } => FloatProvider::Constant(value.0),
            TypedFloat::Abs { input } => unary(self, FloatUnary::Abs, input),
            TypedFloat::Negate { input } => unary(self, FloatUnary::Negate, input),
            TypedFloat::Floor { input } => unary(self, FloatUnary::Floor, input),
            TypedFloat::Ceil { input } => unary(self, FloatUnary::Ceil, input),
            TypedFloat::Round { input } => unary(self, FloatUnary::Round, input),
            TypedFloat::Truncate { input } => unary(self, FloatUnary::Truncate, input),
            TypedFloat::Sqrt { input } => unary(self, FloatUnary::Sqrt, input),
            TypedFloat::Sin { input } => unary(self, FloatUnary::Sin, input),
            TypedFloat::Cos { input } => unary(self, FloatUnary::Cos, input),
            TypedFloat::FromInt { input } => FloatProvider::FromInt(self.int_at("input", input)),
            TypedFloat::Sub { left, right } => binary(self, FloatBinary::Sub, left, right),
            TypedFloat::Div { left, right } => binary(self, FloatBinary::Div, left, right),
            TypedFloat::Mod { left, right } => {
                FloatProvider::Mod(self.float_at("left", left), self.float_at("right", right))
            }
            TypedFloat::Pow { base, exponent } => FloatProvider::Pow(
                self.float_at("base", base),
                self.float_at("exponent", exponent),
            ),
            TypedFloat::Uniform { min, max } => {
                FloatProvider::Uniform(self.float_at("min", min), self.float_at("max", max))
            }
            TypedFloat::Add { inputs } => self.float_aggregate(FloatAggregate::Add, inputs),
            TypedFloat::Mul { inputs } => self.float_aggregate(FloatAggregate::Mul, inputs),
            TypedFloat::Min { inputs } => self.float_aggregate(FloatAggregate::Min, inputs),
            TypedFloat::Max { inputs } => self.float_aggregate(FloatAggregate::Max, inputs),
            TypedFloat::Avg { inputs } => self.float_aggregate(FloatAggregate::Avg, inputs),
            TypedFloat::Length { inputs } => self.float_aggregate(FloatAggregate::Length, inputs),
            TypedFloat::Conditional {
                condition,
                on_true,
                on_false,
            } => FloatProvider::Conditional {
                condition: Box::new(self.test(condition)),
                on_true: self.float_at("on_true", on_true),
                on_false: self.float_or_zero("on_false", on_false.as_ref()),
            },
            TypedFloat::NumberDispatcher { cases, default } => FloatProvider::Dispatcher {
                cases: self.cases(cases, Self::float_at),
                default: self.float_or_zero("default", default.as_ref()),
            },
            TypedFloat::WeightedList { distribution } => FloatProvider::WeightedList {
                total: distribution.total,
                entries: self.weighted(distribution, Self::float_at),
            },
            TypedFloat::EnvironmentAttribute { attribute } => {
                FloatProvider::Environment(*attribute)
            }
            TypedFloat::Storage {
                storage,
                path,
                fallback,
            } => FloatProvider::Storage {
                storage: storage.clone(),
                path: path.parsed().clone(),
                fallback: self.float_or_zero("fallback", fallback.as_ref()),
            },
            TypedFloat::EnchantmentLevel { amount } => {
                FloatProvider::EnchantmentLevel(amount.clone())
            }
        }
    }

    fn cases<P, N, K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        cases: &[DispatchCaseFile<P, K>],
        bake: fn(&mut Self, &str, &P) -> Box<N>,
    ) -> Box<[DispatchCase<N>]> {
        cases
            .iter()
            .enumerate()
            .map(|(number, case)| DispatchCase {
                condition: self.test(&case.condition),
                value: *bake(self, &format!("cases[{number}].value"), &case.value),
            })
            .collect()
    }

    fn weighted<P, N>(
        &mut self,
        distribution: &DistributionFile<P>,
        bake: fn(&mut Self, &str, &P) -> Box<N>,
    ) -> Box<[WeightedEntry<N>]> {
        distribution
            .entries
            .iter()
            .enumerate()
            .map(|(number, entry)| WeightedEntry {
                weight: entry.weight,
                data: *bake(self, &format!("distribution[{number}].data"), &entry.data),
            })
            .collect()
    }

    fn int_aggregate<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        op: IntAggregate,
        inputs: &SetFile<IntProviderFile<K>, K>,
    ) -> IntProvider {
        let inputs = match inputs {
            SetFile::Tag(tag) => self
                .tag_members::<ContextIntProvider, K>(tag, ConditionProblem::UnknownProvider)
                .map(|keys| keys.into_iter().map(|key| self.named_int(key)).collect()),
            SetFile::Many(list) => Some(
                list.iter()
                    .enumerate()
                    .map(|(number, file)| *self.int_at(&format!("inputs[{number}]"), file))
                    .collect(),
            ),
            SetFile::One(file) => Some(Box::new([*self.int_at("inputs", file)]) as Box<[_]>),
        };
        match self.non_empty(inputs) {
            Some(inputs) => IntProvider::Aggregate(op, inputs),
            None => IntProvider::Fault,
        }
    }

    fn float_aggregate<K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        op: FloatAggregate,
        inputs: &SetFile<FloatProviderFile<K>, K>,
    ) -> FloatProvider {
        let inputs = match inputs {
            SetFile::Tag(tag) => self
                .tag_members::<ContextFloatProvider, K>(tag, ConditionProblem::UnknownProvider)
                .map(|keys| keys.into_iter().map(|key| self.named_float(key)).collect()),
            SetFile::Many(list) => Some(
                list.iter()
                    .enumerate()
                    .map(|(number, file)| *self.float_at(&format!("inputs[{number}]"), file))
                    .collect(),
            ),
            SetFile::One(file) => Some(Box::new([*self.float_at("inputs", file)]) as Box<[_]>),
        };
        match self.non_empty(inputs) {
            Some(inputs) => FloatProvider::Aggregate(op, inputs),
            None => FloatProvider::Fault,
        }
    }

    fn non_empty<N>(&mut self, inputs: Option<Box<[N]>>) -> Option<Box<[N]>> {
        let inputs = inputs?;
        if inputs.is_empty() {
            self.report
                .problems
                .push(ConditionProblem::EmptyInputs(self.path(None)));
            return None;
        }
        Some(inputs)
    }

    fn tag_members<R: Registered, K: Borrow<ResourceLocationBuf> + fmt::Display>(
        &mut self,
        tag: &TagName<K>,
        unknown: fn(String) -> ConditionProblem,
    ) -> Option<Vec<&'a ResourceLocationBuf>> {
        let registries = self.registries;
        let members = registries.tags::<R>().and_then(|tags| {
            let names = registries.entries::<R>()?;
            let members = tags.members(tags.id(TagKey::new(tag.0.borrow().as_location()))?);
            members.map(|id| names.name(id)).collect::<Option<Vec<_>>>()
        });
        if members.is_none() {
            self.report.problems.push(unknown(format!("#{}", tag.0)));
        }
        members
    }

    fn named<F: RegistryValue, N>(
        &mut self,
        key: &ResourceLocationBuf,
        registry: &'a Registry<F>,
        kind: MemberKind,
        reference: fn(usize, ContextParams) -> N,
    ) -> Option<N> {
        let index = registry.by_name(key.as_location());
        let steps = self.chain.len().saturating_add(1);
        let reads = match (index, &mut self.named) {
            (None, _) => None,
            (Some(index), NamedSource::Recording(dependencies)) => {
                dependencies.push(Dependency {
                    kind,
                    index: index.index(),
                    steps,
                });
                Some(ContextParams::EMPTY)
            }
            (Some(index), NamedSource::Baked(entries)) => {
                let index = index.index();
                let reach = match kind {
                    MemberKind::IntProvider => entries.ints.get(index).map(|entry| entry.reach),
                    MemberKind::FloatProvider => entries.floats.get(index).map(|entry| entry.reach),
                    MemberKind::Predicate => entries.predicates.get(index).map(|entry| entry.reach),
                };
                reach.map(|reach| {
                    self.report.longest_chain = self
                        .report
                        .longest_chain
                        .max(steps.saturating_add(reach.below));
                    reach.reads
                })
            }
        };
        let Some((index, reads)) = index.zip(reads) else {
            let unknown = match kind {
                MemberKind::Predicate => ConditionProblem::UnknownPredicate,
                MemberKind::IntProvider | MemberKind::FloatProvider => {
                    ConditionProblem::UnknownProvider
                }
            };
            self.report.problems.push(unknown(key.to_string()));
            return None;
        };
        Some(reference(index.index(), reads))
    }

    fn step<N>(&mut self, part: &str, bake: impl FnOnce(&mut Self) -> N) -> Option<N> {
        if self.chain.len() + 1 >= CHAIN_LIMIT {
            let path = self.path(Some(part));
            self.report
                .problems
                .push(ConditionProblem::ChainTooLong(path));
            return None;
        }
        self.chain.push(part.to_owned());
        self.report.longest_chain = self.report.longest_chain.max(self.chain.len());
        let baked = bake(self);
        self.chain.pop();
        Some(baked)
    }

    fn path(&self, last: Option<&str>) -> String {
        let steps: Vec<&str> = self.chain.iter().map(String::as_str).chain(last).collect();
        steps.join(" > ")
    }
}

const fn context_param(target: EntityTarget) -> ContextParam {
    match target {
        EntityTarget::This => ContextParam::ThisEntity,
        EntityTarget::Attacker => ContextParam::AttackingEntity,
        EntityTarget::DirectAttacker => ContextParam::DirectAttackingEntity,
        EntityTarget::AttackingPlayer => ContextParam::LastDamagePlayer,
        EntityTarget::TargetEntity => ContextParam::TargetEntity,
        EntityTarget::InteractingEntity => ContextParam::InteractingEntity,
    }
}

fn score_target(target: &ScoreTargetFile) -> ScoreTarget {
    match target {
        ScoreTargetFile::Bare(target)
        | ScoreTargetFile::Typed(TypedScoreTarget::Context { target }) => {
            ScoreTarget::Entity(context_param(*target))
        }
        ScoreTargetFile::Typed(TypedScoreTarget::Fixed { name }) => {
            ScoreTarget::Name(name.as_str().into())
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Reported<T> {
    pub value: T,
    pub report: BakeReport,
}
