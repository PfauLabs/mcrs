use std::num::NonZeroU64;

use mcrs_minecraft_render_format::depth_pyramid::{ENTRY, PYRAMID};
use wgpu::{
    BindGroup, BindGroupLayout, BindGroupLayoutEntry, BindingType, BufferBindingType, Device,
    ShaderStages,
};

use crate::frame_uniform::FrameUniform;
use mcrs_minecraft_entity_library::{DefinitionRecord, EntityLibrary};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Access {
    ReadWrite,
    ReadOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slot {
    Frame,
    Table,
    Storage { access: Access },
}

const READ: Slot = Slot::Storage {
    access: Access::ReadOnly,
};
const WRITE: Slot = Slot::Storage {
    access: Access::ReadWrite,
};

pub(crate) const SCATTER: [(u32, Slot); 3] = [(0, Slot::Frame), (1, WRITE), (17, READ)];
pub(crate) const CULL: [(u32, Slot); 10] = [
    (0, Slot::Frame),
    (4, READ),
    (5, READ),
    (8, Slot::Table),
    (15, WRITE),
    (19, Slot::Table),
    (21, WRITE),
    (22, READ),
    (26, Slot::Table),
    (27, WRITE),
];
pub(crate) const BUCKET: [(u32, Slot); 4] = [(5, READ), (11, WRITE), (15, WRITE), (27, WRITE)];
pub(crate) const POSE: [(u32, Slot); 10] = [
    (0, Slot::Frame),
    (1, WRITE),
    (5, READ),
    (6, READ),
    (8, Slot::Table),
    (9, READ),
    (11, WRITE),
    (12, WRITE),
    (13, WRITE),
    (15, WRITE),
];
pub(crate) const EXPAND: [(u32, Slot); 11] = [
    (0, Slot::Frame),
    (5, READ),
    (8, Slot::Table),
    (9, READ),
    (10, READ),
    (12, WRITE),
    (13, WRITE),
    (14, WRITE),
    (15, WRITE),
    (19, Slot::Table),
    (20, READ),
];
pub(crate) const PREPARE: [(u32, Slot); 9] = [
    (0, Slot::Frame),
    (1, WRITE),
    (5, READ),
    (15, WRITE),
    (21, WRITE),
    (22, READ),
    (24, WRITE),
    (25, READ),
    (26, Slot::Table),
];
pub(crate) const ARGS: [(u32, Slot); 4] = [
    (0, Slot::Frame),
    (15, WRITE),
    (16, WRITE),
    (26, Slot::Table),
];
pub(crate) const DRAW: [(u32, Slot); 8] = [
    (0, Slot::Frame),
    (5, READ),
    (8, Slot::Table),
    (10, READ),
    (12, READ),
    (13, READ),
    (14, READ),
    (19, Slot::Table),
];

const PASSES: [&[(u32, Slot)]; 8] = [
    &SCATTER, &CULL, &BUCKET, &POSE, &EXPAND, &PREPARE, &ARGS, &DRAW,
];

pub fn passes_fit(limits: &wgpu::Limits) -> bool {
    let fits = |count: usize, limit: u32| u32::try_from(count).is_ok_and(|count| count <= limit);
    PASSES.iter().all(|bindings| {
        let storage = bindings
            .iter()
            .filter(|(_, slot)| matches!(slot, Slot::Storage { .. }))
            .count();
        let uniform = bindings
            .iter()
            .filter(|(_, slot)| matches!(slot, Slot::Frame | Slot::Table))
            .count();
        fits(storage, limits.max_storage_buffers_per_shader_stage)
            && fits(uniform, limits.max_uniform_buffers_per_shader_stage)
    })
}

pub fn tables_fit(library: &EntityLibrary, limits: &wgpu::Limits) -> bool {
    let fits = |bytes: usize, limit: u64| u64::try_from(bytes).is_ok_and(|bytes| bytes <= limit);
    let bones = size_of_val(library.bones.as_slice());
    [
        size_of_val(library.models.as_slice()),
        size_of_val(library.variants.as_slice()),
        library.definitions.len() * size_of::<DefinitionRecord>(),
    ]
    .into_iter()
    .all(|bytes| fits(bytes, limits.max_uniform_buffer_binding_size))
        && fits(bones, limits.max_storage_buffer_binding_size)
}

pub(crate) struct Layouts {
    pub(crate) scatter: BindGroupLayout,
    pub(crate) cull: BindGroupLayout,
    pub(crate) bucket: BindGroupLayout,
    pub(crate) pose: BindGroupLayout,
    pub(crate) expand: BindGroupLayout,
    pub(crate) prepare: BindGroupLayout,
    pub(crate) args: BindGroupLayout,
    pub(crate) draw: BindGroupLayout,
    pub(crate) texture: BindGroupLayout,
    pub(crate) impostor: BindGroupLayout,
    pub(crate) impostor_textures: BindGroupLayout,
    pub(crate) pyramid: BindGroupLayout,
}

impl Layouts {
    pub(crate) fn new(device: &Device) -> Self {
        let compute = |label: &str, bindings: &[(u32, Slot)]| {
            layout(device, label, bindings, |_| ShaderStages::COMPUTE)
        };
        let draw = layout(device, "entity draw", &DRAW, |slot| match slot {
            Slot::Frame => ShaderStages::VERTEX_FRAGMENT,
            _ => ShaderStages::VERTEX,
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("entity textures"),
            entries: &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let (impostor_layout, impostor_textures) = impostor_layouts(device);
        Self {
            scatter: compute("entity scatter", &SCATTER),
            cull: compute("entity cull", &CULL),
            bucket: compute("entity bucket", &BUCKET),
            pose: compute("entity pose", &POSE),
            expand: compute("entity expand", &EXPAND),
            prepare: compute("entity impostor prepare", &PREPARE),
            args: compute("entity args", &ARGS),
            draw,
            texture: texture_layout,
            impostor: impostor_layout,
            impostor_textures,
            pyramid: device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("depth pyramid"),
                entries: &[ENTRY],
            }),
        }
    }

    pub(crate) fn pyramid_stand_in(&self, device: &Device) -> BindGroup {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("entity depth pyramid stand-in"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("entity depth pyramid stand-in"),
            layout: &self.pyramid,
            entries: &[wgpu::BindGroupEntry {
                binding: PYRAMID,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        })
    }
}

fn layout(
    device: &Device,
    label: &str,
    bindings: &[(u32, Slot)],
    stages: impl Fn(Slot) -> ShaderStages,
) -> BindGroupLayout {
    let entries: Vec<BindGroupLayoutEntry> = bindings
        .iter()
        .map(|&(binding, slot)| {
            let visibility = stages(slot);
            match slot {
                Slot::Frame => uniform_entry(binding, visibility),
                Slot::Table => BindGroupLayoutEntry {
                    binding,
                    visibility,
                    ty: BindingType::Buffer {
                        ty: BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                Slot::Storage { access } => storage_entry(binding, access, visibility),
            }
        })
        .collect();
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &entries,
    })
}

fn impostor_layouts(device: &Device) -> (BindGroupLayout, BindGroupLayout) {
    let both = ShaderStages::VERTEX_FRAGMENT;
    let impostor_entries = [
        uniform_entry(0, both),
        storage_entry(24, Access::ReadOnly, both),
    ];
    let impostor_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("entity impostor"),
        entries: &impostor_entries,
    });
    let image_entry = |binding: u32| BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::FRAGMENT,
        ty: BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        },
        count: None,
    };
    let impostor_textures = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("entity impostor images"),
        entries: &[image_entry(0), image_entry(1)],
    });
    (impostor_layout, impostor_textures)
}

fn storage_entry(binding: u32, access: Access, visibility: ShaderStages) -> BindGroupLayoutEntry {
    BindGroupLayoutEntry {
        binding,
        visibility,
        ty: BindingType::Buffer {
            ty: BufferBindingType::Storage {
                read_only: access == Access::ReadOnly,
            },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn uniform_entry(binding: u32, visibility: ShaderStages) -> BindGroupLayoutEntry {
    BindGroupLayoutEntry {
        binding,
        visibility,
        ty: BindingType::Buffer {
            ty: BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: NonZeroU64::new(size_of::<FrameUniform>() as u64),
        },
        count: None,
    }
}
