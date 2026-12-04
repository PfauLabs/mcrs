use bevy::prelude::*;
use bevy::render::renderer::RenderDevice;
use wgpu::util::StagingBelt;

use super::words::TexelStaging;

#[derive(Resource)]
pub(super) struct Staging {
    pub(super) belt: StagingBelt,
    pub(super) texels: TexelStaging,
}

impl Staging {
    pub fn new(device: &RenderDevice, upload: usize) -> Self {
        Self {
            belt: StagingBelt::new(device.wgpu_device().clone(), upload as u64),
            texels: TexelStaging::default(),
        }
    }
}

pub(super) fn recall_staging(If(mut staging): If<ResMut<Staging>>) {
    staging.belt.recall();
}
