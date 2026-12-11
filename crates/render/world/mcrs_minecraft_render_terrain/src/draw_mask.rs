use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::extract_resource::ExtractResource;

use mcrs_minecraft_mesh_format::DrawKind;

#[derive(Resource, Clone, Copy, ExtractResource)]
#[extract_app(RenderApp)]
pub struct DrawMask(pub u32);

impl DrawMask {
    pub(crate) const ALL: u32 = (1 << DrawKind::COUNT) - 1;

    pub(crate) fn drawn(&self, kind: DrawKind) -> bool {
        self.0 & (1 << kind.index()) != 0
    }
}

impl Default for DrawMask {
    fn default() -> Self {
        Self(Self::ALL)
    }
}
