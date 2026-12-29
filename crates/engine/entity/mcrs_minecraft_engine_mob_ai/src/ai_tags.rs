use std::marker::PhantomData;

use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_block_key::fluid_tag_keys::ENTITY_FLOATABLE;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::TagKey;
use mcrs_minecraft_resource_id::Id;

#[derive(Resource, Debug)]
pub struct AiPanicCauses<A: 'static> {
    ids: Vec<Id<DamageType>>,
    ai: PhantomData<fn() -> A>,
}

impl<A> AiPanicCauses<A> {
    #[must_use]
    pub fn new(ids: impl IntoIterator<Item = Id<DamageType>>) -> Self {
        let mut ids: Vec<Id<DamageType>> = ids.into_iter().collect();
        ids.sort_unstable();
        ids.dedup();
        Self {
            ids,
            ai: PhantomData,
        }
    }

    #[must_use]
    pub(crate) fn contains(&self, damage_type: Id<DamageType>) -> bool {
        self.ids.binary_search(&damage_type).is_ok()
    }

    pub(crate) fn in_registries(
        registries: &CurrentRegistries,
        panic_causes: TagKey<'static, DamageType>,
    ) -> Self {
        registries
            .tags::<DamageType>()
            .and_then(|tags| {
                let tag = tags.id(panic_causes)?;
                Some(Self::new(tags.members(tag)))
            })
            .unwrap_or_default()
    }
}

impl<A> Default for AiPanicCauses<A> {
    fn default() -> Self {
        Self::new([])
    }
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AiFloatableFluid {
    pub(crate) water: bool,
}

pub(crate) fn set_floatable_fluid(
    registries: Res<CurrentRegistries>,
    mut floatable: ResMut<AiFloatableFluid>,
) {
    let water = registries.tags::<Fluid>().is_some_and(|tags| {
        tags.id(ENTITY_FLOATABLE)
            .is_some_and(|tag| tags.contains(tag, Fluid::Water.id()))
    });
    floatable.set_if_neq(AiFloatableFluid { water });
}
