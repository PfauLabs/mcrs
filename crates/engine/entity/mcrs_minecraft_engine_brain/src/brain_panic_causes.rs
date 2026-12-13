use std::marker::PhantomData;

use bevy_ecs::resource::Resource;
use mcrs_minecraft_brain_stage::PanicCauses;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::TagKey;

#[derive(Resource, Debug)]
pub struct BrainPanicCauses<B: 'static> {
    pub causes: PanicCauses,
    brain: PhantomData<fn() -> B>,
}

impl<B> BrainPanicCauses<B> {
    #[must_use]
    pub fn new(causes: PanicCauses) -> Self {
        Self {
            causes,
            brain: PhantomData,
        }
    }

    pub(crate) fn in_registries(
        registries: &CurrentRegistries,
        panic_causes: TagKey<'static, DamageType>,
    ) -> Self {
        Self::new(
            registries
                .tags::<DamageType>()
                .and_then(|tags| {
                    let tag = tags.id(panic_causes)?;
                    Some(PanicCauses::new(
                        tags.members(tag)
                            .filter_map(|id| u32::try_from(id.index()).ok()),
                    ))
                })
                .unwrap_or_default(),
        )
    }
}

impl<B> Default for BrainPanicCauses<B> {
    fn default() -> Self {
        Self::new(PanicCauses::default())
    }
}
