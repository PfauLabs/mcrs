use bevy::prelude::Resource;
use mcrs_minecraft_data_value::DataValue;
use mcrs_minecraft_item_component_key::data_component_predicate_type_keys::DataComponentPredicateType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_predicate::BakedComponentPredicate;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceLocation;

use crate::component_case::ComponentCase;

#[derive(Debug, Clone)]
pub(crate) struct PendingCase {
    pub(crate) component: DataComponentType,
    pub(crate) saved: DataValue,
}

#[derive(Debug, Clone)]
pub(crate) struct PendingCondition {
    pub(crate) kind: DataComponentPredicateType,
    pub(crate) saved: DataValue,
}

#[derive(Resource, Default, Debug, Clone)]
pub struct CaseLinks {
    cases: Vec<Option<ComponentCase>>,
    conditions: Vec<Option<BakedComponentPredicate>>,
}

impl CaseLinks {
    pub(crate) fn read<L: NameLookup>(
        pending: &[PendingCase],
        conditions: &[PendingCondition],
        names: &L,
        registries: &Registries,
    ) -> Self {
        let cases = pending
            .iter()
            .map(|case| ComponentCase::read(case.component, case.saved.clone(), names).ok())
            .collect();
        let world = WorldNames { names, registries };
        let conditions = conditions
            .iter()
            .map(|condition| {
                BakedComponentPredicate::bake(
                    condition.kind,
                    condition.saved.as_ref(),
                    &world,
                    registries,
                )
                .ok()
            })
            .collect();
        Self { cases, conditions }
    }

    pub(crate) fn get(&self, slot: u32) -> Option<&ComponentCase> {
        self.cases.get(usize::try_from(slot).ok()?)?.as_ref()
    }

    pub(crate) fn condition(&self, slot: u32) -> Option<&BakedComponentPredicate> {
        self.conditions.get(usize::try_from(slot).ok()?)?.as_ref()
    }
}

struct WorldNames<'a, L> {
    names: &'a L,
    registries: &'a Registries,
}

impl<L: NameLookup> NameLookup for WorldNames<'_, L> {
    fn id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.names.id(table, name).or_else(|| {
            let entries = self.registries.names_of(table.registry())?.len();
            u16::try_from(entries).ok()
        })
    }

    fn name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        self.names.name(table, id)
    }

    fn tag_id(&self, table: NameTable, name: ResourceLocation<'_>) -> Option<u16> {
        self.names.tag_id(table, name).or_else(|| {
            let tags = self.registries.tags_of(table.registry())?.count();
            u16::try_from(tags).ok()
        })
    }

    fn tag_name(&self, table: NameTable, id: u16) -> Option<ResourceLocation<'_>> {
        self.names.tag_name(table, id)
    }

    fn lists_tags(&self) -> bool {
        false
    }

    fn tag_members(&self, _table: NameTable, _id: u16) -> Option<&[u16]> {
        None
    }
}
