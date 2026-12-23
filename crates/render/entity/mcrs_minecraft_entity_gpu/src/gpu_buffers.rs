use wgpu::util::DeviceExt;
use wgpu::{Buffer, BufferDescriptor, BufferUsages, CommandEncoder, Device};

use crate::frame_uniform::FrameUniform;
use mcrs_minecraft_entity_library::{
    Capacities, CullRecord, EntityLibrary, MAX_ARRAYS, MAX_DEFINITIONS, ScatterEntry, StateRecord,
    TickRecord,
};

pub(crate) const COUNTERS: u64 = 64;
const VISIBLE_BYTES: u64 = 8;
const BONE_MATRIX_BYTES: u64 = 48;
const INSTANCE_BYTES: u64 = 80;
const FACE_BYTES: u64 = 8;

#[must_use]
pub fn fitting_capacities(
    library: &EntityLibrary,
    desired_full_rigs: u32,
    limits: &wgpu::Limits,
) -> Option<Capacities> {
    let binding = limits
        .max_storage_buffer_binding_size
        .min(limits.max_buffer_size);
    let definitions = library.definitions.len().clamp(1, MAX_DEFINITIONS) as u64;
    let largest = library.largest_rig();
    let per_rig = [
        definitions.saturating_mul(VISIBLE_BYTES),
        u64::from(largest.bones).saturating_mul(BONE_MATRIX_BYTES),
        definitions.saturating_mul(INSTANCE_BYTES),
    ];
    let mut cap = desired_full_rigs;
    for bytes in per_rig {
        if let Some(quotient) = binding.checked_div(bytes) {
            let max_rigs = u32::try_from(quotient).unwrap_or(u32::MAX);
            cap = cap.min(max_rigs);
        }
    }
    let bound_faces = u32::try_from(binding / FACE_BYTES).unwrap_or(u32::MAX);
    (cap > 0).then(|| {
        let capacities = Capacities::for_cap(largest, cap);
        Capacities {
            faces: capacities.faces.min(bound_faces),
            ..capacities
        }
    })
}

#[must_use]
pub fn slots_fit(library: &EntityLibrary, slot_capacity: u32, limits: &wgpu::Limits) -> bool {
    SlotBuffers::fit(slot_capacity, library.input_values(), limits)
}

pub(crate) struct SlotBuffers {
    pub(crate) capacity: u32,
    pub(crate) input_values: u32,
    pub(crate) ticks: Buffer,
    pub(crate) tick_of_record: Buffer,
    pub(crate) culls: Buffer,
    pub(crate) states: Buffer,
    pub(crate) inputs: Buffer,
}

impl SlotBuffers {
    pub(crate) fn fit(slot_capacity: u32, input_values: u32, limits: &wgpu::Limits) -> bool {
        let binding = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        let input_bytes = u64::from(input_values) * size_of::<f32>() as u64;
        let slot_bytes = input_bytes.max(2 * size_of::<TickRecord>() as u64);
        u64::from(slot_capacity)
            .next_power_of_two()
            .saturating_mul(slot_bytes)
            <= binding
    }

    pub(crate) fn new(device: &Device, capacity: u32, input_values: u32) -> Self {
        let capacity = capacity.max(64);
        let storage = |label: &str, size: u64| {
            device.create_buffer(&BufferDescriptor {
                label: Some(label),
                size,
                usage: BufferUsages::STORAGE | BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        };
        let count = u64::from(capacity);
        Self {
            capacity,
            input_values,
            ticks: storage("entity ticks", 2 * count * size_of::<TickRecord>() as u64),
            tick_of_record: storage("entity tick of record", count * 4),
            culls: storage("entity culls", count * size_of::<CullRecord>() as u64),
            states: storage("entity states", count * size_of::<StateRecord>() as u64),
            inputs: storage(
                "entity inputs",
                count * u64::from(input_values.max(1)) * size_of::<f32>() as u64,
            ),
        }
    }

    pub(crate) fn copy_into(&self, other: &Self, encoder: &mut CommandEncoder) {
        for (from, to) in [
            (&self.ticks, &other.ticks),
            (&self.tick_of_record, &other.tick_of_record),
            (&self.culls, &other.culls),
            (&self.states, &other.states),
            (&self.inputs, &other.inputs),
        ] {
            encoder.copy_buffer_to_buffer(from, 0, to, 0, from.size().min(to.size()));
        }
    }
}

pub(crate) struct StaticBuffers {
    pub(crate) models: Buffer,
    pub(crate) bones: Buffer,
    pub(crate) cuboids: Buffer,
    pub(crate) variants: Buffer,
    pub(crate) cutout: Buffer,
}

impl StaticBuffers {
    pub(crate) fn new(device: &Device, library: &EntityLibrary) -> Self {
        let table = |label: &str, bytes: &[u8], usage: BufferUsages| {
            let padded;
            let contents = if bytes.is_empty() {
                padded = vec![0u8; 64];
                &padded
            } else {
                bytes
            };
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        let (uniform, storage) = (BufferUsages::UNIFORM, BufferUsages::STORAGE);
        Self {
            models: table(
                "entity models",
                bytemuck::cast_slice(&library.models),
                uniform,
            ),
            bones: table(
                "entity bones",
                bytemuck::cast_slice(&library.bones),
                uniform,
            ),
            cuboids: table("entity cuboids", &library.cuboids, storage),
            variants: table(
                "entity variants",
                bytemuck::cast_slice(&library.variants),
                uniform,
            ),
            cutout: table("entity cutout", &library.cutout, storage),
        }
    }
}

pub(crate) struct FrameBuffers {
    pub(crate) uniform: Buffer,
    pub(crate) visible: Buffer,
    pub(crate) bone_matrices: Buffer,
    pub(crate) instances: Buffer,
    pub(crate) faces: Buffer,
    pub(crate) counters: Buffer,
    pub(crate) counters_zero: Buffer,
    pub(crate) indirect: Buffer,
    pub(crate) scatter: Buffer,
    pub(crate) scatter_capacity: u32,
    pub(crate) impostors: Buffer,
    pub(crate) impostor_draws: Buffer,
    pub(crate) draw_base: u64,
    pub(crate) impostor_args: u64,
}

const IMPOSTOR_DRAW_BYTES: u64 = 128;

pub(crate) fn impostor_draws(device: &Device, slots: u32) -> Buffer {
    device.create_buffer(&BufferDescriptor {
        label: Some("entity impostor draws"),
        size: u64::from(slots.max(64)) * IMPOSTOR_DRAW_BYTES,
        usage: BufferUsages::STORAGE,
        mapped_at_creation: false,
    })
}

pub(crate) fn impostor_list(device: &Device, slots: u32) -> Buffer {
    device.create_buffer(&BufferDescriptor {
        label: Some("entity impostors"),
        size: u64::from(slots.max(64)) * 4,
        usage: BufferUsages::STORAGE,
        mapped_at_creation: false,
    })
}

impl FrameBuffers {
    pub(crate) fn new(
        device: &Device,
        capacities: Capacities,
        scatter_capacity: u32,
        definitions: usize,
        arrays: usize,
    ) -> Self {
        let buffer = |label: &str, size: u64, usage: BufferUsages| {
            device.create_buffer(&BufferDescriptor {
                label: Some(label),
                size: size.max(16),
                usage,
                mapped_at_creation: false,
            })
        };
        let storage = BufferUsages::STORAGE | BufferUsages::COPY_SRC;
        let draw_base = definitions.max(1) as u64 * 24;
        let impostor_args = draw_base + arrays.clamp(1, MAX_ARRAYS) as u64 * 16;
        let definitions = definitions.clamp(1, MAX_DEFINITIONS) as u64;
        let arrays = arrays.clamp(1, MAX_ARRAYS) as u64;
        let rigs = u64::from(capacities.full_rigs);
        Self {
            uniform: buffer(
                "entity frame",
                size_of::<FrameUniform>() as u64,
                BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            ),
            visible: buffer(
                "entity visible",
                definitions * rigs * VISIBLE_BYTES,
                storage,
            ),
            bone_matrices: buffer(
                "entity bone matrices",
                u64::from(capacities.bones) * BONE_MATRIX_BYTES,
                storage,
            ),
            instances: buffer(
                "entity instances",
                definitions * rigs * INSTANCE_BYTES,
                storage,
            ),
            faces: buffer(
                "entity faces",
                u64::from(capacities.faces) * FACE_BYTES,
                storage,
            ),
            counters: buffer(
                "entity counters",
                COUNTERS * 4,
                storage | BufferUsages::COPY_DST | BufferUsages::COPY_SRC,
            ),
            counters_zero: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("entity counters zero"),
                contents: &[0u8; (COUNTERS * 4) as usize],
                usage: BufferUsages::COPY_SRC,
            }),
            indirect: buffer(
                "entity indirect",
                (definitions * 6 + arrays * 8 + 12) * 4,
                storage | BufferUsages::INDIRECT,
            ),
            scatter: buffer(
                "entity scatter",
                u64::from(scatter_capacity.max(1)) * size_of::<ScatterEntry>() as u64,
                storage | BufferUsages::COPY_DST,
            ),
            scatter_capacity: scatter_capacity.max(1),
            impostors: impostor_list(device, scatter_capacity),
            impostor_draws: impostor_draws(device, scatter_capacity),
            draw_base,
            impostor_args,
        }
    }

    pub(crate) fn reset_counters(&self, encoder: &mut CommandEncoder) {
        encoder.copy_buffer_to_buffer(&self.counters_zero, 0, &self.counters, 0, COUNTERS * 4);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_entity_animation::ScopeRate;
    use mcrs_minecraft_entity_library::{DefinitionTables, InputLayout, PoseProgram, RigSize};

    fn test_library(max_bones: u32, max_faces: u32) -> EntityLibrary {
        EntityLibrary {
            definitions: vec![DefinitionTables {
                identifier: "minecraft:test".to_owned(),
                first_model: 0,
                models: Vec::new(),
                drawn_bones: Vec::new(),
                scope_rate: ScopeRate::Change,
                palette: Vec::new(),
                part_masks: Vec::new(),
                size: RigSize {
                    cuboids: 1,
                    bones: max_bones,
                    faces: max_faces,
                },
                death_flip: 0.0,
                program: Ok(PoseProgram {
                    wgsl: String::new(),
                    inputs: InputLayout::default(),
                }),
                box_height: 1.0,
                baby_scale: 0.5,
            }],
            ..EntityLibrary::default()
        }
    }

    #[test]
    fn the_slot_buffers_fit_while_the_input_records_stay_within_one_binding() {
        let limits = wgpu::Limits::default();
        for (slots, input_values, fits) in [
            (32_768, 21, true),
            (16_384, 1153, true),
            (16_385, 1153, false),
            (32_768, 1153, false),
        ] {
            assert_eq!(
                SlotBuffers::fit(slots, input_values, &limits),
                fits,
                "{slots} slots of {input_values} values"
            );
        }
    }

    #[test]
    fn the_bones_limit_the_rigs_and_the_faces_keep_their_budget() {
        let default_limits = wgpu::Limits::default();
        let large_limits = wgpu::Limits {
            max_storage_buffer_binding_size: 512 * 1024 * 1024,
            max_buffer_size: 512 * 1024 * 1024,
            ..default_limits.clone()
        };
        let buffer_limited = wgpu::Limits {
            max_buffer_size: 128 * 1024 * 1024,
            ..large_limits.clone()
        };
        let tiny_limits = wgpu::Limits {
            max_storage_buffer_binding_size: 16,
            ..default_limits.clone()
        };
        let capacities = |full_rigs, bones, faces| {
            Some(Capacities {
                full_rigs,
                bones,
                faces,
            })
        };
        for (max_bones, max_faces, rigs, limits, expected) in [
            (
                8,
                600,
                75_000,
                &default_limits,
                capacities(75_000, 600_000, 7_200_000),
            ),
            (
                8,
                30,
                75_000,
                &default_limits,
                capacities(75_000, 600_000, 2_250_000),
            ),
            (8, 600, 1, &default_limits, capacities(1, 8, 600)),
            (
                40,
                600,
                75_000,
                &default_limits,
                capacities(69_905, 2_796_200, 6_710_880),
            ),
            (
                40,
                600,
                75_000,
                &large_limits,
                capacities(75_000, 3_000_000, 7_200_000),
            ),
            (
                40,
                600,
                75_000,
                &buffer_limited,
                capacities(69_905, 2_796_200, 6_710_880),
            ),
            (
                1,
                600,
                300_000,
                &default_limits,
                capacities(300_000, 300_000, 16_777_216),
            ),
            (8, 600, 75_000, &tiny_limits, None),
        ] {
            assert_eq!(
                fitting_capacities(&test_library(max_bones, max_faces), rigs, limits),
                expected,
                "{rigs} rigs of {max_bones} bones and {max_faces} faces"
            );
        }
    }
}
