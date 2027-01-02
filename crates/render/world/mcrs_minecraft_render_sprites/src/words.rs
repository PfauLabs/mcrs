use bevy::render::render_resource::binding_types::{
    storage_buffer_read_only_sized, texture_2d_array,
};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::shader::ShaderDefVal;
use wgpu::util::StagingBelt;

use mcrs_minecraft_render_frame::RenderPath;

#[must_use]
pub fn world_shader_defs(path: RenderPath) -> Vec<ShaderDefVal> {
    path.shader_def()
        .into_iter()
        .chain(Words::shader_def(path))
        .collect()
}

const WORD_ROW_BITS: u32 = 11;
const ROW: u64 = 1 << WORD_ROW_BITS;
const LAYER_ROWS: u64 = ROW / 2;
const FEWEST_LAYERS: u64 = 2;
const WORD: u64 = size_of::<u32>() as u64;
const ARENA_STEP: u64 = 16 << 20;

pub const HEADROOM: usize = 4;

pub struct Words {
    array: Array,
    label: &'static str,
    limit: u64,
}

enum Array {
    Buffer(Buffer),
    Texture(WordTexture),
}

struct WordTexture {
    texture: Texture,
    view: TextureView,
}

pub struct Staged<'a> {
    pub encoder: &'a mut CommandEncoder,
    pub belt: &'a mut StagingBelt,
    pub texels: &'a mut TexelStaging,
    pub device: &'a RenderDevice,
}

#[derive(Default)]
pub struct TexelStaging {
    buffer: Option<Buffer>,
    used: u64,
}

impl TexelStaging {
    pub fn reset(&mut self) {
        self.used = 0;
    }

    pub(crate) fn place(&mut self, bytes: u64, device: &RenderDevice) -> (&Buffer, u64) {
        let end = self.used + bytes;
        if self
            .buffer
            .as_ref()
            .is_none_or(|buffer| end > buffer.size())
        {
            self.buffer = None;
            self.used = 0;
        }
        let at = self.used;
        self.used += bytes;
        let buffer = self.buffer.get_or_insert_with(|| {
            device.create_buffer(&BufferDescriptor {
                label: Some("terrain word staging"),
                size: end.next_power_of_two().max(ROW * WORD),
                usage: BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        });
        (buffer, at)
    }
}

impl Words {
    pub fn new(path: RenderPath, label: &'static str, bytes: u64, device: &RenderDevice) -> Self {
        Self {
            array: Array::new(path, label, bytes, device),
            label,
            limit: bytes,
        }
    }

    pub fn arena(path: RenderPath, label: &'static str, limit: u64, device: &RenderDevice) -> Self {
        Self {
            array: Array::new(path, label, ARENA_STEP.min(limit), device),
            label,
            limit,
        }
    }

    pub fn record_arena(
        label: &'static str,
        limit: u64,
        usage: BufferUsages,
        device: &RenderDevice,
    ) -> Self {
        Self {
            array: Array::records(label, ARENA_STEP.min(limit), usage, device),
            label,
            limit,
        }
    }

    pub fn buffer(&self) -> Option<&Buffer> {
        match &self.array {
            Array::Buffer(buffer) => Some(buffer),
            Array::Texture(_) => None,
        }
    }

    pub fn bytes(&self) -> u64 {
        match &self.array {
            Array::Buffer(buffer) => buffer.size(),
            Array::Texture(words) => {
                let size = words.texture.size();
                let rows = if u64::from(size.height) == LAYER_ROWS {
                    LAYER_ROWS * u64::from(size.depth_or_array_layers)
                } else {
                    u64::from(size.height)
                };
                ROW * rows * WORD
            }
        }
    }

    pub fn fit(&mut self, end: u64, device: &RenderDevice, encoder: &mut CommandEncoder) -> bool {
        if end <= self.bytes() {
            return false;
        }
        let grown = end + end / HEADROOM as u64;
        let rounded = grown / ARENA_STEP * ARENA_STEP
            + ARENA_STEP * u64::from(!grown.is_multiple_of(ARENA_STEP));
        let size = rounded.min(self.limit.max(end));
        bevy::log::info!(
            label = self.label,
            mb = size >> 20,
            "growing a terrain arena"
        );
        self.array = self.grown(size, device, encoder);
        true
    }

    fn grown(&self, bytes: u64, device: &RenderDevice, encoder: &mut CommandEncoder) -> Array {
        match &self.array {
            Array::Buffer(buffer) => {
                let grown = Array::records(self.label, bytes, buffer.usage(), device);
                if let Array::Buffer(target) = &grown {
                    encoder.copy_buffer_to_buffer(buffer, 0, target, 0, buffer.size());
                }
                grown
            }
            Array::Texture(words) => {
                let grown = WordTexture::new(self.label, bytes, device);
                encoder.copy_texture_to_texture(
                    words.texture.as_image_copy(),
                    grown.texture.as_image_copy(),
                    words.texture.size(),
                );
                Array::Texture(grown)
            }
        }
    }

    pub(crate) fn write(&self, offset: u64, data: &[u8], queue: &RenderQueue) {
        match &self.array {
            Array::Buffer(buffer) => queue.write_buffer(buffer, offset, data),
            Array::Texture(words) => words.write(offset, data, queue),
        }
    }

    pub fn stage(&self, offset: u64, data: &[u8], staged: &mut Staged) {
        match &self.array {
            Array::Buffer(buffer) => {
                if let Some(size) = BufferSize::new(data.len() as u64) {
                    staged
                        .belt
                        .write_buffer(staged.encoder, buffer, offset, size)
                        .copy_from_slice(data);
                }
            }
            Array::Texture(words) => words.stage(offset, data, staged),
        }
    }

    #[must_use]
    pub fn layout(path: RenderPath) -> BindGroupLayoutEntryBuilder {
        match path {
            RenderPath::Full => storage_buffer_read_only_sized(false, None),
            RenderPath::Minimal => texture_2d_array(TextureSampleType::Uint),
        }
    }

    fn shader_def(path: RenderPath) -> Option<ShaderDefVal> {
        match path {
            RenderPath::Full => None,
            RenderPath::Minimal => Some(ShaderDefVal::UInt("WORD_ROW_BITS".into(), WORD_ROW_BITS)),
        }
    }

    #[must_use]
    pub fn binding(&self) -> BindingResource<'_> {
        match &self.array {
            Array::Buffer(buffer) => buffer.as_entire_binding(),
            Array::Texture(words) => BindingResource::TextureView(&words.view),
        }
    }
}

impl Array {
    fn new(path: RenderPath, label: &str, bytes: u64, device: &RenderDevice) -> Self {
        match path {
            RenderPath::Full => Self::records(label, bytes, BufferUsages::STORAGE, device),
            RenderPath::Minimal => Self::Texture(WordTexture::new(label, bytes, device)),
        }
    }

    fn records(label: &str, bytes: u64, usage: BufferUsages, device: &RenderDevice) -> Self {
        let wanted = bytes.max(WORD);
        Self::Buffer(device.create_buffer(&BufferDescriptor {
            label: Some(label),
            size: wanted / COPY_BUFFER_ALIGNMENT * COPY_BUFFER_ALIGNMENT
                + COPY_BUFFER_ALIGNMENT * u64::from(!wanted.is_multiple_of(COPY_BUFFER_ALIGNMENT)),
            usage: usage | BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        }))
    }
}

fn extent(words: u64) -> Extent3d {
    let rows = (words / ROW + u64::from(!words.is_multiple_of(ROW))).max(1);
    Extent3d {
        width: ROW as u32,
        height: rows.min(LAYER_ROWS) as u32,
        depth_or_array_layers: (rows / LAYER_ROWS + u64::from(!rows.is_multiple_of(LAYER_ROWS)))
            .max(FEWEST_LAYERS) as u32,
    }
}

fn rectangles(mut word: u64, mut count: u64) -> impl Iterator<Item = (Origin3d, Extent3d)> {
    std::iter::from_fn(move || {
        if count == 0 {
            return None;
        }
        let (x, row) = (word % ROW, word / ROW);
        let (y, layer) = (row % LAYER_ROWS, row / LAYER_ROWS);
        let (width, height) = if x == 0 && count >= ROW {
            (ROW, (count / ROW).min(LAYER_ROWS - y))
        } else {
            ((ROW - x).min(count), 1)
        };
        word += width * height;
        count -= width * height;
        Some((
            Origin3d {
                x: x as u32,
                y: y as u32,
                z: layer as u32,
            },
            Extent3d {
                width: width as u32,
                height: height as u32,
                depth_or_array_layers: 1,
            },
        ))
    })
}

impl WordTexture {
    fn new(label: &str, bytes: u64, device: &RenderDevice) -> Self {
        let texture = device.create_texture(&TextureDescriptor {
            label: Some(label),
            size: extent(bytes / WORD + u64::from(!bytes.is_multiple_of(WORD))),
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::R32Uint,
            usage: TextureUsages::TEXTURE_BINDING
                | TextureUsages::COPY_DST
                | TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&TextureViewDescriptor {
            label: Some(label),
            dimension: Some(TextureViewDimension::D2Array),
            ..TextureViewDescriptor::default()
        });
        Self { texture, view }
    }

    fn split(offset: u64, data: &[u8]) -> impl Iterator<Item = (Origin3d, Extent3d, &[u8])> {
        let mut rest = data;
        rectangles(offset / WORD, data.len() as u64 / WORD).map_while(move |(origin, size)| {
            let bytes = (u64::from(size.width) * u64::from(size.height) * WORD) as usize;
            let (rectangle, tail) = rest.split_at_checked(bytes)?;
            rest = tail;
            Some((origin, size, rectangle))
        })
    }

    fn stage(&self, offset: u64, data: &[u8], staged: &mut Staged) {
        for (origin, size, rectangle) in Self::split(offset, data) {
            let Some(bytes) = BufferSize::new(rectangle.len() as u64) else {
                continue;
            };
            let (buffer, at) = staged.texels.place(bytes.get(), staged.device);
            staged
                .belt
                .write_buffer(staged.encoder, buffer, at, bytes)
                .copy_from_slice(rectangle);
            staged.encoder.copy_buffer_to_texture(
                TexelCopyBufferInfo {
                    buffer,
                    layout: TexelCopyBufferLayout {
                        offset: at,
                        bytes_per_row: (size.height > 1).then_some(size.width * WORD as u32),
                        rows_per_image: None,
                    },
                },
                TexelCopyTextureInfo {
                    origin,
                    ..self.texture.as_image_copy()
                },
                size,
            );
        }
    }

    fn write(&self, offset: u64, data: &[u8], queue: &RenderQueue) {
        for (origin, size, rectangle) in Self::split(offset, data) {
            queue.write_texture(
                TexelCopyTextureInfo {
                    origin,
                    ..self.texture.as_image_copy()
                },
                rectangle,
                TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size.width * WORD as u32),
                    rows_per_image: None,
                },
                size,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_of_words_covers_its_texels_once_in_order() {
        let layer = ROW * LAYER_ROWS;
        let cases = [
            (0, 1),
            (5, ROW - 5),
            (ROW - 1, 2),
            (3, 3 * ROW + 7),
            (layer - ROW - 2, 2 * ROW + 5),
            (0, 2 * layer + 1),
        ];
        for (first, count) in cases {
            let mut next = first;
            for (origin, size) in rectangles(first, count) {
                assert_eq!(size.depth_or_array_layers, 1);
                let row = u64::from(origin.z) * LAYER_ROWS + u64::from(origin.y);
                let start = row * ROW + u64::from(origin.x);
                assert_eq!(start, next, "{first}+{count}");
                assert!(u64::from(origin.x) + u64::from(size.width) <= ROW);
                assert!(u64::from(origin.y) + u64::from(size.height) <= LAYER_ROWS);
                assert!(size.height == 1 || (origin.x == 0 && u64::from(size.width) == ROW));
                next += u64::from(size.width) * u64::from(size.height);
            }
            assert_eq!(next, first + count, "{first}+{count}");
        }
    }

    #[test]
    fn a_texture_grows_by_rows_then_by_layers() {
        let layer = ROW * LAYER_ROWS;
        let cases = [
            (0, (1, 2)),
            (ROW, (1, 2)),
            (ROW + 1, (2, 2)),
            (2 * layer, (LAYER_ROWS as u32, 2)),
            (2 * layer + 1, (LAYER_ROWS as u32, 3)),
        ];
        for (words, (height, layers)) in cases {
            let size = extent(words);
            assert_eq!((size.height, size.depth_or_array_layers), (height, layers));
        }
    }
}
