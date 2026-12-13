use bevy::render::render_resource::binding_types::{
    storage_buffer_read_only_sized, storage_buffer_sized,
};
use bevy::render::render_resource::{
    BindGroupEntry, BindGroupLayoutDescriptor, Buffer, ShaderStages,
};

use mcrs_minecraft_render_sprites::Words;

pub struct CullOrderedEntries<'a> {
    pub groups: &'a Words,
    pub visible: &'a Buffer,
    pub args: &'a Buffer,
    pub cave_visible: &'a Buffer,
    pub sections: &'a Words,
    pub batches: &'a Words,
    pub candidates: &'a Words,
}

impl<'a> CullOrderedEntries<'a> {
    pub const GROUPS: u32 = 0;
    pub const VISIBLE: u32 = 1;
    pub const ARGS: u32 = 2;
    pub const CAVE_VISIBLE: u32 = 3;
    pub const SECTIONS: u32 = 4;
    pub const BATCHES: u32 = 5;
    pub const CANDIDATES: u32 = 7;

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "terrain cull data",
            &[
                storage_buffer_read_only_sized(false, None)
                    .build(Self::GROUPS, ShaderStages::COMPUTE),
                storage_buffer_sized(false, None).build(Self::VISIBLE, ShaderStages::COMPUTE),
                storage_buffer_sized(false, None).build(Self::ARGS, ShaderStages::COMPUTE),
                storage_buffer_sized(false, None).build(Self::CAVE_VISIBLE, ShaderStages::COMPUTE),
                storage_buffer_read_only_sized(false, None)
                    .build(Self::SECTIONS, ShaderStages::COMPUTE),
                storage_buffer_sized(false, None).build(Self::BATCHES, ShaderStages::COMPUTE),
                storage_buffer_sized(false, None).build(Self::CANDIDATES, ShaderStages::COMPUTE),
            ],
        )
    }

    pub fn entries(self) -> [BindGroupEntry<'a>; 7] {
        [
            BindGroupEntry {
                binding: Self::GROUPS,
                resource: self.groups.binding(),
            },
            BindGroupEntry {
                binding: Self::VISIBLE,
                resource: self.visible.as_entire_binding(),
            },
            BindGroupEntry {
                binding: Self::ARGS,
                resource: self.args.as_entire_binding(),
            },
            BindGroupEntry {
                binding: Self::CAVE_VISIBLE,
                resource: self.cave_visible.as_entire_binding(),
            },
            BindGroupEntry {
                binding: Self::SECTIONS,
                resource: self.sections.binding(),
            },
            BindGroupEntry {
                binding: Self::BATCHES,
                resource: self.batches.binding(),
            },
            BindGroupEntry {
                binding: Self::CANDIDATES,
                resource: self.candidates.binding(),
            },
        ]
    }
}

pub struct CullQuadEntries<'a> {
    pub groups: &'a Words,
    pub visible: &'a Buffer,
    pub args: &'a Buffer,
    pub cave_visible: &'a Buffer,
    pub sections: &'a Words,
    pub candidates: &'a Words,
    pub quad_words: &'a Words,
    pub model_words: &'a Words,
}

impl<'a> CullQuadEntries<'a> {
    pub const GROUPS: u32 = 0;
    pub const VISIBLE: u32 = 1;
    pub const ARGS: u32 = 2;
    pub const CAVE_VISIBLE: u32 = 3;
    pub const SECTIONS: u32 = 4;
    pub const CANDIDATES: u32 = 7;
    pub const QUAD_WORDS: u32 = 8;
    pub const MODEL_WORDS: u32 = 9;

    pub fn layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "terrain quad cull data",
            &[
                storage_buffer_read_only_sized(false, None)
                    .build(Self::GROUPS, ShaderStages::COMPUTE),
                storage_buffer_sized(false, None).build(Self::VISIBLE, ShaderStages::COMPUTE),
                storage_buffer_sized(false, None).build(Self::ARGS, ShaderStages::COMPUTE),
                storage_buffer_sized(false, None).build(Self::CAVE_VISIBLE, ShaderStages::COMPUTE),
                storage_buffer_read_only_sized(false, None)
                    .build(Self::SECTIONS, ShaderStages::COMPUTE),
                storage_buffer_sized(false, None).build(Self::CANDIDATES, ShaderStages::COMPUTE),
                storage_buffer_read_only_sized(false, None)
                    .build(Self::QUAD_WORDS, ShaderStages::COMPUTE),
                storage_buffer_read_only_sized(false, None)
                    .build(Self::MODEL_WORDS, ShaderStages::COMPUTE),
            ],
        )
    }

    pub fn entries(self) -> [BindGroupEntry<'a>; 8] {
        [
            BindGroupEntry {
                binding: Self::GROUPS,
                resource: self.groups.binding(),
            },
            BindGroupEntry {
                binding: Self::VISIBLE,
                resource: self.visible.as_entire_binding(),
            },
            BindGroupEntry {
                binding: Self::ARGS,
                resource: self.args.as_entire_binding(),
            },
            BindGroupEntry {
                binding: Self::CAVE_VISIBLE,
                resource: self.cave_visible.as_entire_binding(),
            },
            BindGroupEntry {
                binding: Self::SECTIONS,
                resource: self.sections.binding(),
            },
            BindGroupEntry {
                binding: Self::CANDIDATES,
                resource: self.candidates.binding(),
            },
            BindGroupEntry {
                binding: Self::QUAD_WORDS,
                resource: self.quad_words.binding(),
            },
            BindGroupEntry {
                binding: Self::MODEL_WORDS,
                resource: self.model_words.binding(),
            },
        ]
    }
}
