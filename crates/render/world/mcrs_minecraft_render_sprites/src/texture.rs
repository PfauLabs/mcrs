use std::num::NonZero;

use bevy::prelude::*;
use bevy::render::render_resource::*;
use bevy::render::renderer::RenderDevice;

use mcrs_minecraft_mesh_format::tint::BIOME_TINTS;

use crate::sprite_upload::AtlasUpdate;
use crate::words::Staged;

const TINT_LAYERS: u32 = BIOME_TINTS.len() as u32;

pub struct AtlasSlot {
    pub texture: Texture,
    pub view: TextureView,
    pub(crate) size: u32,
    pub(crate) capacity: u32,
    pub(crate) layers: u32,
}

const FIRST_CAPACITY: u32 = 64;

const ROW_ALIGNMENT: u32 = 256;

const TEXEL_BYTES: NonZero<u32> = NonZero::new(4).unwrap();

fn atlas_texture(index: usize, size: u32, capacity: u32, device: &RenderDevice) -> Texture {
    device.create_texture(&TextureDescriptor {
        label: Some(&format!("terrain atlas {index}")),
        size: Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: capacity,
        },
        mip_level_count: size.trailing_zeros() + 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

const BLANK_LAYERS: u32 = 2;

pub(crate) fn blank_atlas(index: usize, device: &RenderDevice) -> AtlasSlot {
    let texture = atlas_texture(index, 1, BLANK_LAYERS, device);
    AtlasSlot {
        view: array_view(&texture),
        texture,
        size: 1,
        capacity: BLANK_LAYERS,
        layers: 0,
    }
}

pub(crate) fn atlas_staging(bytes: u64, device: &RenderDevice) -> Buffer {
    device.create_buffer(&BufferDescriptor {
        label: Some("terrain atlas staging"),
        size: bytes.max(u64::from(ROW_ALIGNMENT)),
        usage: BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    })
}

fn pitch(width: u32) -> u32 {
    let bytes = width * 4;
    (bytes / ROW_ALIGNMENT + u32::from(!bytes.is_multiple_of(ROW_ALIGNMENT))) * ROW_ALIGNMENT
}

fn staged_bytes(size: u32, levels: usize, layers: u32) -> u64 {
    (0..levels)
        .map(|level| {
            let side = (size >> level).max(1);
            u64::from(pitch(side)) * u64::from(side) * u64::from(layers)
        })
        .sum()
}

pub(crate) struct AtlasWriter<'a> {
    pub device: &'a RenderDevice,
    pub encoder: &'a mut CommandEncoder,
    pub belt: &'a mut wgpu::util::StagingBelt,
    pub staging: &'a mut Buffer,
    pub used: u64,
}

impl AtlasWriter<'_> {
    pub fn apply(
        &mut self,
        index: usize,
        slot: &mut AtlasSlot,
        update: &AtlasUpdate,
    ) -> Result<bool, TooManyLayers> {
        let needed = update.layers;
        let mut rebound = false;
        if slot.size != update.size || needed > slot.capacity {
            let limit = self.device.limits().max_texture_array_layers;
            if needed > limit {
                return Err(TooManyLayers {
                    needed,
                    size: update.size,
                    limit,
                });
            }
            let capacity = needed.max(FIRST_CAPACITY).next_power_of_two().min(limit);
            let texture = atlas_texture(index, update.size, capacity, self.device);
            if slot.size == update.size {
                self.carry(slot, &texture);
            } else {
                slot.layers = 0;
            }
            slot.view = array_view(&texture);
            slot.texture = texture;
            slot.capacity = capacity;
            slot.size = update.size;
            rebound = true;
        }
        debug_assert!(update.first <= slot.layers);
        if update.layers > update.first {
            self.write(
                slot,
                &update.mips,
                update.first,
                update.layers - update.first,
            );
        }
        slot.layers = update.layers;
        Ok(rebound)
    }

    fn carry(&mut self, slot: &AtlasSlot, texture: &Texture) {
        if slot.layers == 0 {
            return;
        }
        let levels = slot.size.trailing_zeros() + 1;
        for level in 0..levels {
            let side = (slot.size >> level).max(1);
            self.encoder.copy_texture_to_texture(
                TexelCopyTextureInfo {
                    texture: &slot.texture,
                    mip_level: level,
                    origin: Origin3d::ZERO,
                    aspect: TextureAspect::All,
                },
                TexelCopyTextureInfo {
                    texture,
                    mip_level: level,
                    origin: Origin3d::ZERO,
                    aspect: TextureAspect::All,
                },
                Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: slot.layers,
                },
            );
        }
    }

    fn write(&mut self, slot: &AtlasSlot, mips: &[Vec<u8>], first_layer: u32, layers: u32) {
        let bytes = staged_bytes(slot.size, mips.len(), layers);
        if self.used + bytes > self.staging.size() {
            *self.staging = atlas_staging((self.used + bytes).next_power_of_two(), self.device);
            self.used = 0;
        }
        let sides =
            std::iter::successors(NonZero::new(slot.size), |side| NonZero::new(side.get() / 2));
        for (level, (data, side)) in mips.iter().zip(sides).enumerate() {
            let side_texels = side.get() as usize;
            let row = side_texels * 4;
            let pitch = pitch(side.get());
            let image = pitch as usize * side_texels;
            let Some(size) = BufferSize::new(image as u64 * u64::from(layers)) else {
                return;
            };
            let offset = self.used;
            let mut view = self
                .belt
                .write_buffer(self.encoder, self.staging, offset, size);
            let whole_layers = (data.len() / (row * side_texels)).min(layers as usize);
            let rows = data
                .as_chunks::<4>()
                .0
                .chunks(side_texels)
                .filter(|texels| texels.len() == side_texels)
                .take(whole_layers * side_texels);
            for (index, texels) in rows.enumerate() {
                let (layer, y) = (index / side_texels, index % side_texels);
                let at = layer * image + y * pitch as usize;
                view.slice(at..at + row)
                    .copy_from_slice(texels.as_flattened());
            }
            drop(view);
            self.encoder.copy_buffer_to_texture(
                TexelCopyBufferInfo {
                    buffer: self.staging,
                    layout: TexelCopyBufferLayout {
                        offset,
                        bytes_per_row: Some(pitch),
                        rows_per_image: Some(side.get()),
                    },
                },
                TexelCopyTextureInfo {
                    texture: &slot.texture,
                    mip_level: level as u32,
                    origin: Origin3d {
                        x: 0,
                        y: 0,
                        z: first_layer,
                    },
                    aspect: TextureAspect::All,
                },
                Extent3d {
                    width: side.get(),
                    height: side.get(),
                    depth_or_array_layers: layers,
                },
            );
            self.used += size.get();
        }
    }
}

pub(crate) fn array_view(texture: &Texture) -> TextureView {
    texture.create_view(&TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    })
}

pub(crate) fn atlas_sampler(device: &RenderDevice) -> Sampler {
    device.create_sampler(&SamplerDescriptor {
        label: Some("terrain atlas"),
        address_mode_u: AddressMode::ClampToEdge,
        address_mode_v: AddressMode::ClampToEdge,
        mag_filter: FilterMode::Nearest,
        min_filter: FilterMode::Nearest,
        mipmap_filter: MipmapFilterMode::Linear,
        ..default()
    })
}

pub(crate) fn create_tints([width, height]: [u32; 2], device: &RenderDevice) -> (Texture, Sampler) {
    let texture = device.create_texture(&TextureDescriptor {
        label: Some("terrain tints"),
        size: Extent3d {
            width,
            height,
            depth_or_array_layers: TINT_LAYERS,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let sampler = device.create_sampler(&SamplerDescriptor {
        label: Some("terrain tints"),
        address_mode_u: AddressMode::Repeat,
        address_mode_v: AddressMode::Repeat,
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        ..default()
    });
    (texture, sampler)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooManyLayers {
    pub needed: u32,
    pub size: u32,
    pub limit: u32,
}

impl std::fmt::Display for TooManyLayers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} sprites are {size}x{size}, but this device binds at most {} array layers",
            self.needed,
            self.limit,
            size = self.size
        )
    }
}

impl std::error::Error for TooManyLayers {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShortTints {
    pub len: usize,
    pub layer: u32,
}

impl std::fmt::Display for ShortTints {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} bytes of tints hold no whole layer of {} bytes",
            self.len, self.layer
        )
    }
}

impl std::error::Error for ShortTints {}

pub fn stage_tint_square(
    tints: &Texture,
    origin: [u32; 2],
    size: NonZero<u32>,
    data: &[u8],
    staged: &mut Staged,
) -> Result<(), ShortTints> {
    let row = size.saturating_mul(TEXEL_BYTES);
    let layer_len = row.saturating_mul(size);
    let size = size.get();
    let pitch = pitch(size);
    let image = pitch as usize * size as usize;
    let count = (data.len() / layer_len.get() as usize).min(TINT_LAYERS as usize);
    let layers = data.chunks(layer_len.get() as usize).take(count);
    let Some(bytes) = BufferSize::new((image * count) as u64) else {
        return Err(ShortTints {
            len: data.len(),
            layer: layer_len.get(),
        });
    };
    let (buffer, offset) = staged.texels.place(bytes.get(), staged.device);
    let mut view = staged
        .belt
        .write_buffer(staged.encoder, buffer, offset, bytes);
    for (layer, src) in layers.enumerate() {
        for (y, src) in src.chunks(row.get() as usize).enumerate() {
            let at = layer * image + y * pitch as usize;
            view.slice(at..at + row.get() as usize).copy_from_slice(src);
        }
    }
    drop(view);
    staged.encoder.copy_buffer_to_texture(
        TexelCopyBufferInfo {
            buffer,
            layout: TexelCopyBufferLayout {
                offset,
                bytes_per_row: Some(pitch),
                rows_per_image: Some(size),
            },
        },
        TexelCopyTextureInfo {
            texture: tints,
            mip_level: 0,
            origin: Origin3d {
                x: origin[0],
                y: origin[1],
                z: 0,
            },
            aspect: TextureAspect::All,
        },
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: count as u32,
        },
    );
    Ok(())
}
