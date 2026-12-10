use bevy::render::render_resource::binding_types::{
    storage_buffer_read_only_sized, storage_buffer_sized,
};
use bevy::render::render_resource::{
    BindGroupEntry, BindGroupLayoutDescriptor, Buffer, ShaderStages,
};

use mcrs_minecraft_render_sprites::Words;

pub mod cull {
    use super::{
        BindGroupEntry, BindGroupLayoutDescriptor, Buffer, ShaderStages, Words,
        storage_buffer_read_only_sized, storage_buffer_sized,
    };

    pub const GROUPS: u32 = 0;
    pub const VISIBLE: u32 = 1;
    pub const ARGS: u32 = 2;
    pub const CAVE_VISIBLE: u32 = 3;
    pub const SECTIONS: u32 = 4;
    pub const BATCHES: u32 = 5;
    pub const CANDIDATES: u32 = 7;
    pub const QUAD_WORDS: u32 = 8;
    pub const MODEL_WORDS: u32 = 9;

    pub struct OrderedEntries<'a> {
        pub groups: &'a Words,
        pub visible: &'a Buffer,
        pub args: &'a Buffer,
        pub cave_visible: &'a Buffer,
        pub sections: &'a Words,
        pub batches: &'a Words,
        pub candidates: &'a Words,
    }

    pub fn ordered_layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "terrain cull data",
            &[
                storage_buffer_read_only_sized(false, None).build(GROUPS, ShaderStages::COMPUTE),
                storage_buffer_sized(false, None).build(VISIBLE, ShaderStages::COMPUTE),
                storage_buffer_sized(false, None).build(ARGS, ShaderStages::COMPUTE),
                storage_buffer_sized(false, None).build(CAVE_VISIBLE, ShaderStages::COMPUTE),
                storage_buffer_read_only_sized(false, None).build(SECTIONS, ShaderStages::COMPUTE),
                storage_buffer_sized(false, None).build(BATCHES, ShaderStages::COMPUTE),
                storage_buffer_sized(false, None).build(CANDIDATES, ShaderStages::COMPUTE),
            ],
        )
    }

    pub fn ordered_entries(entries: OrderedEntries<'_>) -> [BindGroupEntry<'_>; 7] {
        [
            BindGroupEntry {
                binding: GROUPS,
                resource: entries.groups.binding(),
            },
            BindGroupEntry {
                binding: VISIBLE,
                resource: entries.visible.as_entire_binding(),
            },
            BindGroupEntry {
                binding: ARGS,
                resource: entries.args.as_entire_binding(),
            },
            BindGroupEntry {
                binding: CAVE_VISIBLE,
                resource: entries.cave_visible.as_entire_binding(),
            },
            BindGroupEntry {
                binding: SECTIONS,
                resource: entries.sections.binding(),
            },
            BindGroupEntry {
                binding: BATCHES,
                resource: entries.batches.binding(),
            },
            BindGroupEntry {
                binding: CANDIDATES,
                resource: entries.candidates.binding(),
            },
        ]
    }

    pub struct QuadEntries<'a> {
        pub groups: &'a Words,
        pub visible: &'a Buffer,
        pub args: &'a Buffer,
        pub cave_visible: &'a Buffer,
        pub sections: &'a Words,
        pub candidates: &'a Words,
        pub quad_words: &'a Words,
        pub model_words: &'a Words,
    }

    pub fn quad_layout() -> BindGroupLayoutDescriptor {
        BindGroupLayoutDescriptor::new(
            "terrain quad cull data",
            &[
                storage_buffer_read_only_sized(false, None).build(GROUPS, ShaderStages::COMPUTE),
                storage_buffer_sized(false, None).build(VISIBLE, ShaderStages::COMPUTE),
                storage_buffer_sized(false, None).build(ARGS, ShaderStages::COMPUTE),
                storage_buffer_sized(false, None).build(CAVE_VISIBLE, ShaderStages::COMPUTE),
                storage_buffer_read_only_sized(false, None).build(SECTIONS, ShaderStages::COMPUTE),
                storage_buffer_sized(false, None).build(CANDIDATES, ShaderStages::COMPUTE),
                storage_buffer_read_only_sized(false, None)
                    .build(QUAD_WORDS, ShaderStages::COMPUTE),
                storage_buffer_read_only_sized(false, None)
                    .build(MODEL_WORDS, ShaderStages::COMPUTE),
            ],
        )
    }

    pub fn quad_entries(entries: QuadEntries<'_>) -> [BindGroupEntry<'_>; 8] {
        [
            BindGroupEntry {
                binding: GROUPS,
                resource: entries.groups.binding(),
            },
            BindGroupEntry {
                binding: VISIBLE,
                resource: entries.visible.as_entire_binding(),
            },
            BindGroupEntry {
                binding: ARGS,
                resource: entries.args.as_entire_binding(),
            },
            BindGroupEntry {
                binding: CAVE_VISIBLE,
                resource: entries.cave_visible.as_entire_binding(),
            },
            BindGroupEntry {
                binding: SECTIONS,
                resource: entries.sections.binding(),
            },
            BindGroupEntry {
                binding: CANDIDATES,
                resource: entries.candidates.binding(),
            },
            BindGroupEntry {
                binding: QUAD_WORDS,
                resource: entries.quad_words.binding(),
            },
            BindGroupEntry {
                binding: MODEL_WORDS,
                resource: entries.model_words.binding(),
            },
        ]
    }
}
