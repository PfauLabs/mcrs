use std::marker::PhantomData;

use bevy_ecs::resource::Resource;
use mcrs_minecraft_entity_data_key::registry_keys::DamageType;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource::TagKey;

#[derive(Resource, Debug)]
pub struct AiPanicCauses<A: 'static> {
    ids: Vec<u32>,
    ai: PhantomData<fn() -> A>,
}

impl<A> AiPanicCauses<A> {
    #[must_use]
    pub fn new(ids: impl IntoIterator<Item = u32>) -> Self {
        let mut ids: Vec<u32> = ids.into_iter().collect();
        ids.sort_unstable();
        ids.dedup();
        Self {
            ids,
            ai: PhantomData,
        }
    }

    #[must_use]
    pub(crate) fn contains(&self, damage_type: u32) -> bool {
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
                Some(Self::new(
                    tags.members(tag)
                        .filter_map(|id| u32::try_from(id.index()).ok()),
                ))
            })
            .unwrap_or_default()
    }
}

impl<A> Default for AiPanicCauses<A> {
    fn default() -> Self {
        Self::new([])
    }
}
