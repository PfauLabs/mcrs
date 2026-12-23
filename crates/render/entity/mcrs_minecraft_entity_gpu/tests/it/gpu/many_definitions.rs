use std::collections::{BTreeMap, BTreeSet};

use crate::support;
use mcrs_minecraft_entity_gpu::{
    EntityFrameCounts, EntityGpu, FrameUniform, RigBuffer, tables_fit,
};
use mcrs_minecraft_entity_library::{
    CULL_FULL_RIG_ONLY, CULL_VALID, Capacities, CullRecord, DefinitionSource, EntityLibrary,
    EntityPack, StateRecord, TickRecord, f16_up,
};
use mcrs_minecraft_entity_view::{EntityViews, Freshness, SlotArena};
use wgpu::CommandEncoderDescriptor;

const TICK: u32 = 1000;
const DEFINITIONS: usize = 20;
const OVERFLOW: usize = 5;
const UNIFORM_TABLE_BONES: usize = 1365;

fn place_entity(arena: &mut SlotArena, library: &EntityLibrary, definition: usize, x: i32) -> u32 {
    let model = library.definitions[definition]
        .models
        .iter()
        .find_map(|model| *model)
        .unwrap();
    let slot = arena.allocate();
    arena.write_state(
        slot,
        StateRecord {
            definition: definition as u16,
            layer_mask: 1,
            layers: [[model, 0], [0; 2], [0; 2], [0; 2]],
            hurt_start: -1e9,
            scale: f16_up(1.0),
            clock_offset: TICK as i32,
            input: u32::MAX,
            ..StateRecord::default()
        },
    );
    arena.write_tick(
        slot,
        TICK,
        TickRecord {
            block: [x, 64, 0],
            ..TickRecord::default()
        },
        Freshness::Fresh,
    );
    arena.write_cull(
        slot,
        CullRecord {
            block: [x, 64, 0],
            radius: f16_up(2.0),
            flags: CULL_VALID | CULL_FULL_RIG_ONLY | EntityViews::WORLD.cull_flags(),
        },
    );
    slot
}

fn world_frame() -> FrameUniform {
    FrameUniform {
        frustum: [[0.0, 0.0, 0.0, 1.0]; 5],
        tick: TICK,
        viewport: [854.0, 480.0],
        view: EntityViews::WORLD.frame_bit(),
        ..FrameUniform::default()
    }
}

fn run_frame(
    gpu: &support::Gpu,
    entity_gpu: &mut EntityGpu,
    arena: &mut SlotArena,
    frame: &FrameUniform,
) -> (EntityFrameCounts, Vec<[u32; 2]>, Vec<[f32; 4]>) {
    let upload = arena.take_upload();
    let mut encoder = gpu
        .device
        .create_command_encoder(&CommandEncoderDescriptor::default());
    entity_gpu.upload(&gpu.device, &gpu.queue, &mut encoder, upload.records());
    entity_gpu.write_frame(&gpu.queue, frame, upload.slot_count);
    entity_gpu.encode_compute(&mut encoder, None, None);
    gpu.queue.submit([encoder.finish()]);

    let counts = EntityFrameCounts::of(bytemuck::cast_slice(
        &gpu.read_rig(entity_gpu, RigBuffer::Counters),
    ));
    let visible = bytemuck::cast_slice(&gpu.read_rig(entity_gpu, RigBuffer::Visible)).to_vec();
    let bones = bytemuck::cast_slice(&gpu.read_rig(entity_gpu, RigBuffer::BoneMatrices)).to_vec();
    (counts, visible, bones)
}

fn has_non_zero_bone(bones: &[[f32; 4]], first_bone: u32) -> bool {
    let start = first_bone as usize * 3;
    bones[start..start + 3]
        .iter()
        .flatten()
        .any(|value| *value != 0.0)
}

#[test]
fn more_than_sixteen_definitions_cull_bucket_pose_and_expand() {
    let Some(gpu) = support::Gpu::new() else {
        eprintln!("skipped: no adapter, the many definitions test needs a GPU");
        return;
    };
    let pack = EntityPack::corpus().unwrap();
    let base = pack.sources();
    let (pig_index, _) = pack.entity("minecraft:pig").unwrap();
    let (frog_index, _) = pack.entity("minecraft:frog").unwrap();
    let mut sources: Vec<DefinitionSource<'_>> = base.clone();
    while sources.len() + 1 < DEFINITIONS {
        sources.push(base[pig_index]);
    }
    sources.push(base[frog_index]);
    let library = EntityLibrary::build(&sources, &[support::white_texture()], 2048);
    assert_eq!(library.definitions.len(), DEFINITIONS);
    assert!(library.diagnostics.is_empty(), "{:?}", library.diagnostics);
    assert!(tables_fit(&library, &wgpu::Limits::default()));

    let capacities = Capacities::for_cap(library.largest_rig(), DEFINITIONS as u32);
    let mut entity_gpu = gpu.entity_gpu(&library, capacities, 64);
    let frame = world_frame();
    let mut arena = SlotArena::new();

    let last_def = DEFINITIONS - 1;
    let last_slot = place_entity(&mut arena, &library, last_def, 0);
    let (single_counts, single_visible, single_bones) =
        run_frame(&gpu, &mut entity_gpu, &mut arena, &frame);
    assert_eq!(single_counts.full_rigs, 1);
    assert_eq!(single_counts.dropped, 0);
    assert!(single_counts.faces > 0);
    assert_eq!(single_visible[0][0], last_slot);
    assert!(has_non_zero_bone(&single_bones, single_visible[0][1]));

    let mut slot_def = BTreeMap::from([(last_slot, last_def)]);
    for definition in 0..last_def {
        let slot = place_entity(
            &mut arena,
            &library,
            definition,
            (definition + 1) as i32 * 2,
        );
        slot_def.insert(slot, definition);
    }
    let (counts, visible, bones) = run_frame(&gpu, &mut entity_gpu, &mut arena, &frame);
    assert_eq!(counts.full_rigs, DEFINITIONS as u32);
    assert_eq!(counts.dropped, 0);
    assert!(counts.faces > single_counts.faces);
    let bucketed_defs: Vec<usize> = visible[..DEFINITIONS]
        .iter()
        .map(|&[slot, first_bone]| {
            assert!(has_non_zero_bone(&bones, first_bone));
            slot_def[&slot]
        })
        .collect();
    assert_eq!(bucketed_defs, (0..DEFINITIONS).collect::<Vec<_>>());

    let mut all_slots: BTreeSet<u32> = slot_def.keys().copied().collect();
    for extra in 0..OVERFLOW {
        all_slots.insert(place_entity(
            &mut arena,
            &library,
            last_def - extra,
            (DEFINITIONS + extra) as i32 * 2,
        ));
    }
    let (capped_counts, capped_visible, _) = run_frame(&gpu, &mut entity_gpu, &mut arena, &frame);
    assert_eq!(capped_counts.full_rigs, DEFINITIONS as u32);
    assert_eq!(capped_counts.dropped, OVERFLOW as u32);
    assert_eq!(
        capped_counts.wanted_full_rigs(),
        (DEFINITIONS + OVERFLOW) as u32
    );
    let capped_slots: BTreeSet<u32> = capped_visible[..DEFINITIONS]
        .iter()
        .map(|entry| entry[0])
        .collect();
    assert_eq!(capped_slots.len(), DEFINITIONS);
    assert!(capped_slots.is_subset(&all_slots));
}

#[test]
fn a_rig_without_room_for_its_bones_is_not_in_the_visible_list() {
    let Some(gpu) = support::Gpu::new() else {
        eprintln!("skipped: no adapter, the bone overflow test needs a GPU");
        return;
    };
    let pack = EntityPack::corpus().unwrap();
    let library = EntityLibrary::build(&pack.sources(), &[support::white_texture()], 2048);
    let (pig_index, _) = pack.entity("minecraft:pig").unwrap();
    let pig_model = library.definitions[pig_index]
        .models
        .iter()
        .find_map(|model| *model)
        .unwrap();
    let pig_bones = u32::from(library.models[usize::from(pig_model)].bone_count);
    let capacities = Capacities {
        full_rigs: 16,
        bones: pig_bones * 2,
        faces: 256,
    };
    let mut entity_gpu = gpu.entity_gpu(&library, capacities, 64);

    let mut arena = SlotArena::new();
    let expected: BTreeSet<u32> = (0..4i32)
        .map(|i| place_entity(&mut arena, &library, pig_index, i * 2))
        .collect();
    let (counts, visible, _) = run_frame(&gpu, &mut entity_gpu, &mut arena, &world_frame());
    assert_eq!(counts.full_rigs, 2);
    assert_eq!(counts.dropped, 2);
    assert_eq!(counts.refused, 2);
    let drawn: BTreeSet<u32> = visible[..2].iter().map(|entry| entry[0]).collect();
    assert_eq!(drawn.len(), 2);
    assert!(drawn.is_subset(&expected));
}

#[test]
fn a_library_with_more_bones_than_a_uniform_table_poses_its_last_definition() {
    let Some(gpu) = support::Gpu::new() else {
        eprintln!("skipped: no adapter, the bone table test needs a GPU");
        return;
    };
    let base = EntityPack::corpus().unwrap().sources();
    let (source, alone) = base
        .iter()
        .map(|source| {
            let library = EntityLibrary::build(&[*source], &[support::white_texture()], 2048);
            (*source, library)
        })
        .max_by_key(|(_, library)| library.bones.len())
        .unwrap();
    let copies = UNIFORM_TABLE_BONES / alone.bones.len() + 1;
    let filler = DefinitionSource {
        geometries: &vec![source.geometries; copies].concat(),
        ..source
    };
    let many = EntityLibrary::build(&[filler, source], &[support::white_texture()], 2048);
    assert!(many.bones.len() - alone.bones.len() > UNIFORM_TABLE_BONES);
    assert!(tables_fit(&many, &wgpu::Limits::default()));

    let pose_last = |library: &EntityLibrary| {
        let capacities = Capacities::for_cap(library.largest_rig(), 1);
        let mut entity_gpu = gpu.entity_gpu(library, capacities, 64);
        let mut arena = SlotArena::new();
        place_entity(&mut arena, library, library.definitions.len() - 1, 0);
        run_frame(&gpu, &mut entity_gpu, &mut arena, &world_frame())
    };
    let (counts, visible, bones) = pose_last(&many);
    assert_eq!(counts.full_rigs, 1);
    assert!(counts.faces > 0);
    assert!(has_non_zero_bone(&bones, visible[0][1]));
    assert_eq!((counts, visible, bones), pose_last(&alone));
}
