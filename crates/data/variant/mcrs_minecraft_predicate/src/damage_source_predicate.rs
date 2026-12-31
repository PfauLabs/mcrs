use fixedbitset::FixedBitSet;
use glam::DVec3;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_item_shape::NameIds;
use mcrs_minecraft_location_predicate::LocationView;
use mcrs_minecraft_registries::{Refs, Registries, Resolved, registry_value};
use mcrs_minecraft_resource_id::Id;
use serde::{Deserialize, Serialize};

use crate::baked_entity_predicate::BakedEntityPredicate;
use crate::entity_predicate::EntityPredicate;
use crate::entity_view::EntityView;
use crate::predicate_issue::PredicateIssue;
use crate::predicate_scratch::PredicateScratch;
use crate::predicate_tables::PredicateTables;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamageSource<E> {
    pub damage_type: Id<DamageType>,
    pub direct_entity: Option<E>,
    pub causing_entity: Option<E>,
}

impl<E: PartialEq> DamageSource<E> {
    #[must_use]
    pub fn is_direct(&self) -> bool {
        self.direct_entity == self.causing_entity
    }
}

#[registry_value]
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct DamageSourcePredicate<M: Refs = Resolved> {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tags: Vec<DamageTagPredicate<M>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    direct_entity: Option<EntityPredicate<M>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source_entity: Option<EntityPredicate<M>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    is_direct: Option<bool>,
}

#[registry_value]
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub(crate) struct DamageTagPredicate<M: Refs = Resolved> {
    id: M::Set<DamageType>,
    expected: bool,
}

impl DamageSourcePredicate {
    pub fn bake<L: NameIds>(
        &self,
        registries: &Registries,
        definitions: &BlockDefinitions,
        names: &L,
    ) -> Result<BakedDamageSourcePredicate, PredicateIssue> {
        let tags = self
            .tags
            .iter()
            .map(|tag| {
                Ok(BakedDamageTag {
                    types: tag
                        .id
                        .members(registries.tags())
                        .map(|ids| ids.iter().map(|id| id.index()).collect())
                        .ok_or(PredicateIssue::UnloadedDamageTypeTags)?,
                    expected: tag.expected,
                })
            })
            .collect::<Result<_, PredicateIssue>>()?;
        let entity = |predicate: Option<&EntityPredicate>| {
            predicate
                .map(|predicate| predicate.bake(registries, definitions, names))
                .transpose()
        };
        Ok(BakedDamageSourcePredicate {
            tags,
            direct_entity: entity(self.direct_entity.as_ref())?,
            source_entity: entity(self.source_entity.as_ref())?,
            is_direct: self.is_direct,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BakedDamageSourcePredicate {
    pub(crate) tags: Box<[BakedDamageTag]>,
    pub(crate) direct_entity: Option<BakedEntityPredicate>,
    pub(crate) source_entity: Option<BakedEntityPredicate>,
    pub(crate) is_direct: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BakedDamageTag {
    pub(crate) types: FixedBitSet,
    pub(crate) expected: bool,
}

impl BakedDamageSourcePredicate {
    #[must_use]
    pub fn matches<W: LocationView + EntityView>(
        &self,
        world: &W,
        origin: Option<DVec3>,
        source: Option<DamageSource<W::Entity>>,
        tables: PredicateTables<'_>,
        scratch: &mut PredicateScratch,
    ) -> bool {
        let Some(source) = source else {
            return false;
        };
        let entity = |predicate: Option<&BakedEntityPredicate>,
                      entity: Option<W::Entity>,
                      scratch: &mut PredicateScratch| {
            predicate
                .is_none_or(|predicate| predicate.matches(world, origin, entity, tables, scratch))
        };
        self.tags
            .iter()
            .all(|tag| tag.types.contains(source.damage_type.index()) == tag.expected)
            && self
                .is_direct
                .is_none_or(|direct| direct == source.is_direct())
            && entity(self.direct_entity.as_ref(), source.direct_entity, scratch)
            && entity(self.source_entity.as_ref(), source.causing_entity, scratch)
    }
}
