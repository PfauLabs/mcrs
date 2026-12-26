use alloc::{boxed::Box, vec::Vec};

use crate::{ResourceLocation, ResourceLocationBuf, rl};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnabledFeatures(Box<[ResourceLocationBuf]>);

impl EnabledFeatures {
    pub const VANILLA: ResourceLocation<'static> = rl!("minecraft:vanilla");

    pub fn flags(&self) -> impl Iterator<Item = ResourceLocation<'_>> {
        self.0.iter().map(ResourceLocationBuf::as_location)
    }

    pub fn allows<'r>(&self, required: impl IntoIterator<Item = ResourceLocation<'r>>) -> bool {
        required.into_iter().all(|flag| {
            self.0
                .binary_search_by(|enabled| enabled.as_location().cmp(&flag))
                .is_ok()
        })
    }
}

impl Default for EnabledFeatures {
    fn default() -> Self {
        Self(Box::from([Self::VANILLA.to_buf()]))
    }
}

impl FromIterator<ResourceLocationBuf> for EnabledFeatures {
    fn from_iter<I: IntoIterator<Item = ResourceLocationBuf>>(flags: I) -> Self {
        let mut flags: Vec<_> = flags.into_iter().collect();
        flags.sort_unstable();
        flags.dedup();
        Self(flags.into_boxed_slice())
    }
}
