use std::collections::BTreeMap;
use std::num::NonZero;

use crate::support;
use mcrs_minecraft_entity_gpu::{EntityFrameCounts, EntityGpu, FrameUniform, RigBuffer};
use mcrs_minecraft_entity_library::{
    CULL_FULL_RIG_ONLY, CULL_VALID, Capacities, CullRecord, EntityLibrary, EntityPack, StateRecord,
    TextureImage, TickRecord, f16_up,
};
use mcrs_minecraft_entity_view::{EntityViews, Freshness, SlotArena};
use wgpu::CommandEncoderDescriptor;

const TICK: u32 = 1000;
const RIGS: usize = 8;
const FITTING: usize = 5;
const REFUSED: u32 = (RIGS - FITTING) as u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct DrawRange {
    cutout: bool,
    array: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct DrawnFace {
    range: DrawRange,
    record: u32,
}

#[derive(Clone, Copy)]
struct TestRig {
    layers: [[u16; 2]; 2],
    mask: u8,
}

struct Scene<'a> {
    gpu: &'a support::Gpu,
    library: &'a EntityLibrary,
    definition: usize,
    flags: u16,
}

impl Scene<'_> {
    fn draw(
        &self,
        entity_gpu: &mut EntityGpu,
        rigs: &[TestRig],
    ) -> (EntityFrameCounts, BTreeMap<u32, Vec<DrawnFace>>) {
        let mut arena = SlotArena::new();
        for rig in rigs {
            let slot = arena.allocate();
            let [first, second] = rig.layers;
            arena.write_state(
                slot,
                StateRecord {
                    definition: self.definition as u16,
                    layer_mask: rig.mask,
                    layers: [first, second, [0; 2], [0; 2]],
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
                    block: [0, 64, 0],
                    ..TickRecord::default()
                },
                Freshness::Fresh,
            );
            arena.write_cull(
                slot,
                CullRecord {
                    block: [0, 64, 0],
                    radius: f16_up(2.0),
                    flags: self.flags | CULL_VALID | EntityViews::WORLD.cull_flags(),
                },
            );
        }
        let upload = arena.take_upload();
        let frame = FrameUniform {
            frustum: [[0.0, 0.0, 0.0, 1.0]; 5],
            tick: TICK,
            viewport: [854.0, 480.0],
            view: EntityViews::WORLD.frame_bit(),
            ..FrameUniform::default()
        };
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        entity_gpu.upload(
            &self.gpu.device,
            &self.gpu.queue,
            &mut encoder,
            upload.records(),
        );
        entity_gpu.write_frame(&self.gpu.queue, &frame, upload.slot_count);
        entity_gpu.encode_compute(&mut encoder, None, None);
        self.gpu.queue.submit([encoder.finish()]);

        let counters = self.gpu.read_rig(entity_gpu, RigBuffer::Counters);
        let visible = self.gpu.read_rig(entity_gpu, RigBuffer::Visible);
        let faces = self.gpu.read_rig(entity_gpu, RigBuffer::Faces);
        let indirect = self.gpu.read_rig(entity_gpu, RigBuffer::Indirect);
        let visible: &[[u32; 2]] = bytemuck::cast_slice(&visible);
        let faces: &[[u32; 2]] = bytemuck::cast_slice(&faces);
        let indirect: &[u32] = bytemuck::cast_slice(&indirect);
        let arrays = self.library.arrays.len();
        let opaque_draws = self.library.definitions.len() * 6;
        let cutout_draws = opaque_draws + arrays * 4 + 12;
        let mut drawn: BTreeMap<u32, Vec<DrawnFace>> = BTreeMap::new();
        for (cutout, draws) in [(false, opaque_draws), (true, cutout_draws)] {
            for array in 0..arrays {
                let draw = &indirect[draws + array * 4..][..4];
                let first = draw[2] as usize / 4;
                for [index, record] in &faces[first..first + draw[1] as usize] {
                    let [slot, _] = visible[*index as usize];
                    drawn.entry(slot).or_default().push(DrawnFace {
                        range: DrawRange { cutout, array },
                        record: *record,
                    });
                }
            }
        }
        for faces in drawn.values_mut() {
            faces.sort_unstable();
        }
        (
            EntityFrameCounts::of(bytemuck::cast_slice(&counters)),
            drawn,
        )
    }
}

fn opaque(side: u32) -> TextureImage {
    TextureImage {
        identifier: format!("test:opaque_{side}"),
        width: NonZero::new(side).unwrap(),
        height: side,
        rgba: vec![255; (side * side * 4) as usize],
    }
}

fn unloaded(side: u32) -> TextureImage {
    TextureImage {
        identifier: format!("test:unloaded_{side}"),
        rgba: Vec::new(),
        ..opaque(side)
    }
}

#[test]
fn a_rig_without_room_for_its_faces_is_no_full_rig_and_the_others_keep_all_faces() {
    let Some(gpu) = support::Gpu::new() else {
        eprintln!("skipped: no adapter, the face budget test needs a GPU");
        return;
    };
    let pack = EntityPack::corpus().unwrap();
    for (second_side, second_array, flags, impostors, dropped) in [
        (16, 0, CULL_FULL_RIG_ONLY, 0, REFUSED),
        (16, 0, 0, REFUSED, 0),
        (32, 1, CULL_FULL_RIG_ONLY, 0, REFUSED),
        (32, 1, 0, REFUSED, 0),
    ] {
        let case = format!("{second_side} texels, cull flags {flags:#x}");
        let library = EntityLibrary::build(
            &pack.sources(),
            &[
                opaque(16),
                unloaded(16),
                opaque(second_side),
                unloaded(second_side),
            ],
            2048,
        );
        assert_eq!(library.arrays.len(), second_array + 1);
        let (definition, _) = pack.entity("minecraft:pig").unwrap();
        let model = library.definitions[definition]
            .models
            .iter()
            .find_map(|model| *model)
            .unwrap();
        let record = library.models[usize::from(model)];
        let rig_faces = 2 * u32::from(record.face_count);
        let capacities = Capacities {
            faces: (FITTING as u32 + 1) * rig_faces - 1,
            ..Capacities::for_cap(library.largest_rig(), 64)
        };
        let scene = Scene {
            gpu: &gpu,
            library: &library,
            definition,
            flags,
        };
        let mut entity_gpu = gpu.entity_gpu(&library, capacities, 64);

        let range = |cutout, array| DrawRange { cutout, array };
        let kinds = [
            (
                [[model, 0], [model, 3]],
                [range(false, 0), range(true, second_array)],
            ),
            (
                [[model, 1], [model, 2]],
                [range(true, 0), range(false, second_array)],
            ),
        ];
        let whole = kinds.map(|(layers, ranges)| {
            let mut faces = Vec::new();
            for (layer, range) in ranges.into_iter().enumerate() {
                let alone = TestRig {
                    layers,
                    mask: 1 << layer,
                };
                let (_, drawn) = scene.draw(&mut entity_gpu, &[alone]);
                let layer_faces = drawn.into_values().next().unwrap();
                assert!(layer_faces.iter().all(|face| face.range == range));
                faces.extend(layer_faces);
            }
            faces.sort_unstable();
            faces
        });

        let rigs: Vec<TestRig> = (0..RIGS)
            .map(|rig| TestRig {
                layers: kinds[rig % 2].0,
                mask: 0b11,
            })
            .collect();
        let (counts, drawn) = scene.draw(&mut entity_gpu, &rigs);
        let expected: BTreeMap<u32, Vec<DrawnFace>> = drawn
            .keys()
            .map(|slot| (*slot, whole[*slot as usize % 2].clone()))
            .collect();
        assert_eq!(drawn, expected, "{case}");
        assert_eq!(drawn.len(), FITTING);
        assert_eq!(
            counts,
            EntityFrameCounts {
                full_rigs: FITTING as u32,
                impostors,
                faces: expected
                    .values()
                    .flatten()
                    .filter(|face| !face.range.cutout)
                    .count() as u32,
                dropped,
                refused: REFUSED,
                wanted_bones: RIGS as u32 * u32::from(record.bone_count),
                wanted_faces: RIGS as u32 * rig_faces,
            },
            "{case}"
        );
    }
}
