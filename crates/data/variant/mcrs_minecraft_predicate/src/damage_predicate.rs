use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_registries::{Named, Refs, Registries, Resolve, Resolved};
use mcrs_minecraft_value_provider::bounds::MinMaxBounds;
use serde::{Deserialize, Deserializer};

use crate::baked_damage_source_predicate::BakedDamageSourcePredicate;
use crate::baked_entity_predicate::BakedEntityPredicate;
use crate::damage_source::DamageSource;
use crate::damage_source_predicate::DamageSourcePredicate;
use crate::entity_predicate::EntityPredicate;
use crate::entity_view::EntityView;
use crate::predicate_issue::PredicateIssue;
use crate::predicate_scratch::PredicateScratch;
use crate::predicate_tables::PredicateTables;
use mcrs_minecraft_location_predicate::LocationView;

#[derive(Clone, Debug, PartialEq, Resolve)]
pub struct DamagePredicate<M: Refs = Resolved> {
    dealt: MinMaxBounds<f64>,
    taken: MinMaxBounds<f64>,
    source_entity: Option<EntityPredicate<M>>,
    blocked: Option<bool>,
    source: Option<DamageSourcePredicate<M>>,
}

impl<'de> Deserialize<'de> for DamagePredicate<Named> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Repr {
            #[serde(default)]
            dealt: MinMaxBounds<f64>,
            #[serde(default)]
            taken: MinMaxBounds<f64>,
            #[serde(default)]
            source_entity: Option<EntityPredicate<Named>>,
            #[serde(default)]
            blocked: Option<bool>,
            #[serde(default, rename = "type")]
            source: Option<DamageSourcePredicate<Named>>,
        }

        let Repr {
            dealt,
            taken,
            source_entity,
            blocked,
            source,
        } = Repr::deserialize(d)?;
        Ok(DamagePredicate {
            dealt,
            taken,
            source_entity,
            blocked,
            source,
        })
    }
}

impl DamagePredicate {
    pub fn bake<L: NameLookup>(
        &self,
        registries: &Registries,
        definitions: &BlockDefinitions,
        names: &L,
    ) -> Result<BakedDamagePredicate, PredicateIssue> {
        Ok(BakedDamagePredicate {
            dealt: self.dealt,
            taken: self.taken,
            source_entity: self
                .source_entity
                .as_ref()
                .map(|predicate| predicate.bake(registries, definitions, names))
                .transpose()?,
            blocked: self.blocked,
            source: self
                .source
                .as_ref()
                .map(|predicate| predicate.bake(registries, definitions, names))
                .transpose()?,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BakedDamagePredicate {
    dealt: MinMaxBounds<f64>,
    taken: MinMaxBounds<f64>,
    source_entity: Option<BakedEntityPredicate>,
    blocked: Option<bool>,
    source: Option<BakedDamageSourcePredicate>,
}

impl BakedDamagePredicate {
    #[must_use]
    pub fn matches<W: LocationView + EntityView>(
        &self,
        world: &W,
        event: &DamageEvent<W::Entity>,
        tables: PredicateTables<'_>,
        scratch: &mut PredicateScratch,
    ) -> bool {
        let origin = world.position(event.player);
        self.dealt.matches(event.dealt)
            && self.taken.matches(event.taken)
            && self.blocked.is_none_or(|blocked| blocked == event.blocked)
            && self.source_entity.as_ref().is_none_or(|predicate| {
                predicate.matches(world, origin, event.source.causing_entity, tables, scratch)
            })
            && self.source.as_ref().is_none_or(|predicate| {
                predicate.matches(world, origin, Some(event.source), tables, scratch)
            })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamageEvent<E> {
    pub player: E,
    pub source: DamageSource<E>,
    pub dealt: f64,
    pub taken: f64,
    pub blocked: bool,
}
