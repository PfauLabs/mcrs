use bevy::prelude::*;
use bevy::render::render_resource::*;
use bevy::render::renderer::RenderDevice;

use super::render_path::RenderPath;
use super::shared_types::AnimationFrame;
use super::texture::{
    AtlasSlot, AtlasWriter, array_view, atlas_sampler, atlas_staging, blank_atlas, create_lightmap,
    create_tints,
};
use super::words::{Staged, Words};
use super::{Budget, SpriteEntry, SpriteUpload};
use mcrs_minecraft_mesh_format::pack::{MAX_SPRITE_ARRAYS, MAX_SPRITES};

pub struct Sprites {
    pub atlases: [AtlasSlot; MAX_SPRITE_ARRAYS],
    pub atlas_sampler: Sampler,
    pub(crate) tints: Texture,
    pub(crate) tints_view: TextureView,
    pub(crate) tint_sampler: Sampler,
    pub(crate) lightmap: Texture,
    pub(crate) lightmap_view: TextureView,
    pub(crate) lightmap_sampler: Sampler,
    pub frames: Words,
    pub table: Words,
}

impl Sprites {
    #[must_use]
    pub fn lightmap_view(&self) -> &TextureView {
        &self.lightmap_view
    }

    #[must_use]
    pub fn lightmap_sampler(&self) -> &Sampler {
        &self.lightmap_sampler
    }

    pub(crate) fn new(path: RenderPath, budget: &Budget, device: &RenderDevice) -> Self {
        let table = |label, row: usize| Words::new(path, label, (MAX_SPRITES * row) as u64, device);
        let (tints, tint_sampler) = create_tints(budget, device);
        let (lightmap, lightmap_sampler) = create_lightmap(device);
        Self {
            atlases: std::array::from_fn(|index| blank_atlas(index, device)),
            atlas_sampler: atlas_sampler(device),
            tints_view: array_view(&tints),
            tints,
            tint_sampler,
            lightmap_view: lightmap.create_view(&TextureViewDescriptor::default()),
            lightmap,
            lightmap_sampler,
            frames: table("terrain animation frames", size_of::<AnimationFrame>()),
            table: table("terrain sprite table", size_of::<SpriteEntry>()),
        }
    }

    pub(crate) fn update(
        &mut self,
        upload: &SpriteUpload,
        device: &RenderDevice,
        staged: &mut Staged,
    ) -> (usize, bool) {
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
            rebound |= writer.apply(index, slot, update);
        }
        let mut spent = writer.used as usize;
        let bytes: &[u8] = bytemuck::cast_slice(table);
        let offset = u64::from(*table_from) * size_of::<SpriteEntry>() as u64;
        self.table.stage(offset, bytes, staged);
        spent += bytes.len();
        info!(
            layers = ?atlases.iter().map(|u| (u.size, u.layers - u.first)).collect::<Vec<_>>(),
            sprites = table.len(),
            animations = animations.len(),
            bytes = spent,
            rebound,
            "added sprites"
        );
        (spent, rebound)
    }
}

const FIRST_STAGING_BYTES: u64 = 1 << 20;
