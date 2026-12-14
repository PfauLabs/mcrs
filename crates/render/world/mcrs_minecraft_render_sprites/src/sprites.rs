use std::num::NonZero;

use bevy::prelude::*;
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderDevice, RenderQueue};

use mcrs_minecraft_mesh_format::pack::{MAX_SPRITE_ARRAYS, MAX_SPRITES};
use mcrs_minecraft_render_frame::RenderPath;
use mcrs_minecraft_render_layout::{AnimationFrame, SpriteEntry};

use crate::sprite_animations::{PinnedTick, SpriteAnimations, TICKS_PER_SECOND};
use crate::sprite_upload::SpriteUpload;
use crate::texture::{
    AtlasSlot, AtlasWriter, TooManyLayers, array_view, atlas_sampler, atlas_staging, blank_atlas,
    create_tints,
};
use crate::words::{Staged, Words};

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SpritesSystems;

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpriteBudget {
    pub tint_size: [NonZero<u32>; 2],
    pub upload: usize,
}

pub fn tint_texel(block: i32, span: NonZero<u32>) -> u32 {
    let rest = block.unsigned_abs() % span;
    if block < 0 && rest != 0 {
        span.get() - rest
    } else {
        rest
    }
}

#[derive(Resource)]
pub struct Sprites {
    pub atlases: [AtlasSlot; MAX_SPRITE_ARRAYS],
    pub atlas_sampler: Sampler,
    pub tints: Texture,
    pub tints_view: TextureView,
    pub tint_sampler: Sampler,
    pub frames: Words,
    pub table: Words,
    pub(crate) animations: SpriteAnimations,
}

impl Sprites {
    fn new(path: RenderPath, tint_size: [NonZero<u32>; 2], device: &RenderDevice) -> Self {
        let table = |label, row: usize| Words::new(path, label, (MAX_SPRITES * row) as u64, device);
        let (tints, tint_sampler) = create_tints(tint_size.map(NonZero::get), device);
        Self {
            atlases: std::array::from_fn(|index| blank_atlas(index, device)),
            atlas_sampler: atlas_sampler(device),
            tints_view: array_view(&tints),
            tints,
            tint_sampler,
            frames: table("terrain animation frames", size_of::<AnimationFrame>()),
            table: table("terrain sprite table", size_of::<SpriteEntry>()),
            animations: SpriteAnimations::default(),
        }
    }

    pub fn update(
        &mut self,
        upload: &SpriteUpload,
        device: &RenderDevice,
        staged: &mut Staged,
    ) -> Result<(usize, bool), TooManyLayers> {
        let mut staging = atlas_staging(FIRST_STAGING_BYTES, device);
        let mut writer = AtlasWriter {
            device,
            encoder: &mut *staged.encoder,
            belt: &mut *staged.belt,
            staging: &mut staging,
            used: 0,
        };
        let SpriteUpload {
            atlases,
            table_from,
            table,
            animations,
        } = upload;
        let mut rebound = false;
        for (index, (slot, update)) in self.atlases.iter_mut().zip(atlases).enumerate() {
            rebound |= writer.apply(index, slot, update)?;
        }
        let mut spent = writer.used as usize;
        let bytes: &[u8] = bytemuck::cast_slice(table);
        let offset = u64::from(*table_from) * size_of::<SpriteEntry>() as u64;
        self.table.stage(offset, bytes, staged);
        self.animations.replace(animations);
        spent += bytes.len();
        info!(
            layers = ?atlases.iter().map(|u| (u.size, u.layers - u.first)).collect::<Vec<_>>(),
            sprites = table.len(),
            animations = animations.len(),
            bytes = spent,
            rebound,
            "added sprites"
        );
        Ok((spent, rebound))
    }
}

const FIRST_STAGING_BYTES: u64 = 1 << 20;

pub(crate) fn init_sprites(
    mut commands: Commands,
    budget: Res<SpriteBudget>,
    path: Res<RenderPath>,
    device: Res<RenderDevice>,
) {
    commands.insert_resource(Sprites::new(*path, budget.tint_size, &device));
}

pub(crate) fn write_animation_frames(
    If(mut sprites): If<ResMut<Sprites>>,
    time: Res<Time>,
    pinned: Option<Res<PinnedTick>>,
    queue: Res<RenderQueue>,
) {
    let ticks = match pinned {
        Some(pinned) => pinned.0 as f64,
        None => time.elapsed_secs_f64() * TICKS_PER_SECOND,
    };
    let Sprites {
        frames, animations, ..
    } = &mut *sprites;
    animations.advance(ticks, frames, &queue);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tint_texel_wraps_a_block_into_the_span_from_below_zero() {
        let span = |value| NonZero::new(value).unwrap();
        for (block, size, texel) in [
            (0, 48, 0),
            (50, 48, 2),
            (-16, 48, 32),
            (-48, 48, 0),
            (-49, 48, 47),
            (-16, 512, 496),
            (i32::MIN, 3, 1),
            (i32::MAX, 3, 1),
        ] {
            assert_eq!(tint_texel(block, span(size)), texel, "{block} in {size}");
        }
    }
}
