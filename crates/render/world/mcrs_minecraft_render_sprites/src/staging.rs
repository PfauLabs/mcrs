use bevy::prelude::*;
use bevy::render::renderer::RenderDevice;
use wgpu::util::StagingBelt;

use crate::sprites::SpriteBudget;
use crate::words::TexelStaging;

#[derive(Resource)]
pub struct Staging {
    pub belt: StagingBelt,
    pub texels: TexelStaging,
}

impl Staging {
    fn new(device: &RenderDevice, upload: usize) -> Self {
        Self {
            belt: StagingBelt::new(device.wgpu_device().clone(), upload as u64),
            texels: TexelStaging::default(),
        }
    }
}

pub(crate) fn init_staging(
    mut commands: Commands,
    budget: Res<SpriteBudget>,
    device: Res<RenderDevice>,
) {
    commands.insert_resource(Staging::new(&device, budget.upload));
}

pub(crate) fn recall_staging(If(mut staging): If<ResMut<Staging>>) {
    staging.belt.recall();
}
