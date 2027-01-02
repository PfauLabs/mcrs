use crate::support;
use mcrs_minecraft_entity_gpu::{EntityFrameCounts, RigBuffer};
use mcrs_minecraft_entity_library::{Capacities, EntityLibrary, StateRecord};
use mcrs_minecraft_entity_view::{EntityViews, SlotArena};
use mcrs_minecraft_resource_fixtures::entity_pack;
use wgpu::CommandEncoderDescriptor;

#[test]
fn a_view_draws_only_the_slots_whose_view_set_holds_its_bit() {
    let Some(gpu) = support::Gpu::new() else {
        eprintln!("skipped: no adapter, the view mask test needs a GPU");
        return;
    };
    let pack = entity_pack();
    let library = EntityLibrary::build(&pack.sources(), &[support::white_texture()], 2048);
    let (definition, _) = pack.entity("minecraft:pig").unwrap();
    let model = library
        .definitions
        .get(definition)
        .and_then(|tables| tables.models.iter().find_map(|model| *model))
        .unwrap();
    let mut arena = SlotArena::new();
    let mut place = |views: EntityViews| {
        support::place_rig(
            &mut arena,
            StateRecord {
                definition: definition as u16,
                layer_mask: 1,
                layers: [[model, 0], [0; 2], [0; 2], [0; 2]],
                ..StateRecord::default()
            },
            [0, 64, 0],
            views.cull_flags(),
        )
    };
    let world = place(EntityViews::WORLD);
    let figure = place(EntityViews::FIGURE);

    let capacities = Capacities::for_cap(library.largest_rig(), 64);
    let mut entity_gpu = gpu.entity_gpu(&library, capacities, arena.capacity());
    let upload = arena.take_upload();
    let mut encoder = gpu
        .device
        .create_command_encoder(&CommandEncoderDescriptor::default());
    entity_gpu.upload(&gpu.device, &gpu.queue, &mut encoder, upload.records());
    gpu.queue.submit([encoder.finish()]);

    for (view, drawn) in [(EntityViews::WORLD, world), (EntityViews::FIGURE, figure)] {
        let frame = support::open_frame(view);
        let mut encoder = gpu
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        entity_gpu.write_frame(&gpu.queue, &frame, upload.slot_count);
        entity_gpu.encode_compute(&mut encoder, None, None);
        gpu.queue.submit([encoder.finish()]);

        let counts = EntityFrameCounts::of(bytemuck::cast_slice(
            &gpu.read_rig(&entity_gpu, RigBuffer::Counters).unwrap(),
        ));
        assert_eq!(
            counts.full_rigs, 1,
            "{view:?}: one of the two slots is visible"
        );
        let visible: Vec<[u32; 2]> =
            bytemuck::cast_slice(&gpu.read_rig(&entity_gpu, RigBuffer::Visible).unwrap()).to_vec();
        assert_eq!(
            visible.first().map(|entry| entry.first()),
            Some(Some(&drawn)),
            "{view:?}: the visible slot is the one of the view"
        );
    }
}
