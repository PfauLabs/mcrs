use mcrs_minecraft_loot_condition::{
    Condition, ContextParam, FloatProvider, IntProvider, NamedEntries,
};
use mcrs_minecraft_predicate::BakedEntityPredicate;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KnownEntities {
    VictimAndAttackers,
    Victim,
}

#[derive(Clone, Copy)]
pub(crate) struct HitFacts<'a> {
    pub named: &'a NamedEntries,
    pub entities: KnownEntities,
}

impl HitFacts<'_> {
    pub(crate) fn offers(self, condition: &Condition) -> bool {
        match condition {
            Condition::Never => true,
            Condition::Named { index, .. } => self
                .named
                .predicates
                .get(*index)
                .is_some_and(|entry| self.offers(&entry.node)),
            Condition::Inverted(term) => self.offers(term),
            Condition::AnyOf(terms) | Condition::AllOf(terms) => {
                terms.iter().all(|term| self.offers(term))
            }
            Condition::RandomChance(chance) => self.offers_float(chance),
            Condition::LocationCheck { predicate, .. } => predicate.is_none(),
            Condition::EntityProperties { target, predicate } => predicate
                .as_deref()
                .is_none_or(|predicate| self.offers_entity(*target, predicate)),
            Condition::DamageSourceProperties(predicate) => {
                predicate.as_deref().is_none_or(|predicate| {
                    predicate.entity_predicates().all(|entity| {
                        self.entities == KnownEntities::VictimAndAttackers
                            && entity.reads_only_type()
                    })
                })
            }
            Condition::IntValueCheck(check) => {
                check.providers().all(|provider| self.offers_int(provider))
            }
            Condition::FloatValueCheck(check) => check
                .providers()
                .all(|provider| self.offers_float(provider)),
            Condition::SurvivesExplosion
            | Condition::TableBonus { .. }
            | Condition::MatchBlock { .. }
            | Condition::MatchTool(_)
            | Condition::EnchantedBonus(_)
            | Condition::KilledByPlayer
            | Condition::EntityScores { .. }
            | Condition::WeatherCheck { .. }
            | Condition::TimeCheck(_)
            | Condition::EnchantmentActiveCheck { .. }
            | Condition::EnvironmentAttributeCheck(_) => false,
        }
    }

    fn offers_entity(self, target: ContextParam, predicate: &BakedEntityPredicate) -> bool {
        let known = match target {
            ContextParam::ThisEntity => true,
            ContextParam::AttackingEntity | ContextParam::DirectAttackingEntity => {
                self.entities == KnownEntities::VictimAndAttackers
            }
            _ => false,
        };
        known && predicate.reads_only_type()
    }

    fn offers_float(self, provider: &FloatProvider) -> bool {
        match provider {
            FloatProvider::Fault
            | FloatProvider::Constant(_)
            | FloatProvider::EnchantmentLevel(_) => true,
            FloatProvider::Named { index, .. } => self
                .named
                .floats
                .get(*index)
                .is_some_and(|entry| self.offers_float(&entry.node)),
            FloatProvider::Unary(_, term) => self.offers_float(term),
            FloatProvider::FromInt(term) => self.offers_int(term),
            FloatProvider::Binary(_, left, right)
            | FloatProvider::Mod(left, right)
            | FloatProvider::Pow(left, right)
            | FloatProvider::Uniform(left, right) => {
                self.offers_float(left) && self.offers_float(right)
            }
            FloatProvider::Aggregate(_, terms) => terms.iter().all(|term| self.offers_float(term)),
            FloatProvider::Conditional {
                condition,
                on_true,
                on_false,
            } => {
                self.offers(condition) && self.offers_float(on_true) && self.offers_float(on_false)
            }
            FloatProvider::Dispatcher { cases, default } => {
                cases
                    .iter()
                    .all(|case| self.offers(&case.condition) && self.offers_float(&case.value))
                    && self.offers_float(default)
            }
            FloatProvider::WeightedList { entries, .. } => {
                entries.iter().all(|entry| self.offers_float(&entry.data))
            }
            FloatProvider::Environment(_) | FloatProvider::Storage { .. } => false,
        }
    }

    fn offers_int(self, provider: &IntProvider) -> bool {
        match provider {
            IntProvider::Fault | IntProvider::Constant(_) => true,
            IntProvider::Named { index, .. } => self
                .named
                .ints
                .get(*index)
                .is_some_and(|entry| self.offers_int(&entry.node)),
            IntProvider::Unary(_, term) => self.offers_int(term),
            IntProvider::FromFloat(term) => self.offers_float(term),
            IntProvider::Binary(_, left, right)
            | IntProvider::Pow(left, right)
            | IntProvider::Uniform(left, right) => self.offers_int(left) && self.offers_int(right),
            IntProvider::Aggregate(_, terms) => terms.iter().all(|term| self.offers_int(term)),
            IntProvider::Conditional {
                condition,
                on_true,
                on_false,
            } => self.offers(condition) && self.offers_int(on_true) && self.offers_int(on_false),
            IntProvider::Dispatcher { cases, default } => {
                cases
                    .iter()
                    .all(|case| self.offers(&case.condition) && self.offers_int(&case.value))
                    && self.offers_int(default)
            }
            IntProvider::WeightedList { entries, .. } => {
                entries.iter().all(|entry| self.offers_int(&entry.data))
            }
            IntProvider::Binomial(trials, chance) => {
                self.offers_int(trials) && self.offers_float(chance)
            }
            IntProvider::Environment(_)
            | IntProvider::Storage { .. }
            | IntProvider::Score { .. } => false,
        }
    }
}
