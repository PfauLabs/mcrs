use bevy::prelude::Resource;
use mcrs_minecraft_item::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;

use crate::component_case::ComponentCase;

#[derive(Debug, Clone)]
pub(crate) struct PendingCase {
    pub(crate) component: DataComponentType,
    pub(crate) saved: NbtTag,
}

#[derive(Resource, Default, Debug, Clone)]
pub struct CaseLinks {
    cases: Vec<Option<ComponentCase>>,
}

impl CaseLinks {
    pub(crate) fn read<L: NameLookup>(pending: &[PendingCase], names: &L) -> Self {
        let cases = pending
            .iter()
            .map(|case| ComponentCase::read(case.component, case.saved.clone(), names).ok())
            .collect();
        Self { cases }
    }

    pub(crate) fn get(&self, slot: u32) -> Option<&ComponentCase> {
        self.cases.get(usize::try_from(slot).ok()?)?.as_ref()
    }
}
