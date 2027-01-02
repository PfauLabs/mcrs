mod gpu;

pub use gpu::Gpu;

use mcrs_minecraft_entity_gpu::{EntityGpu, FrameUniform};
use mcrs_minecraft_entity_library::{
    CULL_VALID, CullRecord, StateRecord, TextureImage, TickRecord, f16_up,
};
use mcrs_minecraft_entity_view::{EntityViews, Freshness, SlotArena};
use wgpu::CommandEncoderDescriptor;

pub const TICK: u32 = 1000;

pub fn run_compute(
    gpu: &Gpu,
    entity_gpu: &mut EntityGpu,
    arena: &mut SlotArena,
    frame: &FrameUniform,
) {
    let upload = arena.take_upload();
    let mut encoder = gpu
        .device
        .create_command_encoder(&CommandEncoderDescriptor::default());
    entity_gpu.upload(&gpu.device, &gpu.queue, &mut encoder, upload.records());
    entity_gpu.write_frame(&gpu.queue, frame, upload.slot_count);
    entity_gpu.encode_compute(&mut encoder, None, None);
    gpu.queue.submit([encoder.finish()]);
}

pub fn place_rig(arena: &mut SlotArena, state: StateRecord, block: [i32; 3], flags: u16) -> u32 {
    let slot = arena.allocate();
    arena.write_state(
        slot,
        StateRecord {
            hurt_start: -1e9,
            scale: f16_up(1.0),
            clock_offset: TICK as i32,
            input: u32::MAX,
            ..state
        },
    );
    arena.write_tick(
        slot,
        TICK,
        TickRecord {
            block,
            ..TickRecord::default()
        },
        Freshness::Fresh,
    );
    arena.write_cull(
        slot,
        CullRecord {
            block,
            radius: f16_up(2.0),
            flags: CULL_VALID | flags,
        },
    );
    slot
}

pub fn open_frame(view: EntityViews) -> FrameUniform {
    FrameUniform {
        frustum: [[0.0, 0.0, 0.0, 1.0]; 5],
        tick: TICK,
        viewport: [854.0, 480.0],
        view: view.frame_bit(),
        ..FrameUniform::default()
    }
}

pub fn white_texture() -> TextureImage {
    TextureImage {
        identifier: "test:white".into(),
        width: std::num::NonZero::new(16).unwrap(),
        height: 16,
        rgba: vec![255; 16 * 16 * 4],
    }
}
