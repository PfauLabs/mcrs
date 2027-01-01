use mcrs_minecraft_entity_gpu::{DrawTargets, EntityGpu, FrameUniform, RigBuffer};
use mcrs_minecraft_entity_library::{
    CULL_VALID, Capacities, CullRecord, EntityLibrary, StateRecord, TextureImage, TickRecord,
    f16_up,
};
use mcrs_minecraft_entity_view::{EntityViews, Freshness, SlotArena};
use wgpu::CommandEncoderDescriptor;

pub const TICK: u32 = 1000;

pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub name: String,
}

impl Gpu {
    pub fn new() -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = futures_lite::future::block_on(instance.request_adapter(
            &wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                ..Default::default()
            },
        ))
        .ok()?;
        let info = adapter.get_info();
        let (device, queue) =
            futures_lite::future::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("entity render test"),
                required_features: adapter.features() & wgpu::Features::TIMESTAMP_QUERY,
                required_limits: wgpu::Limits::default(),
                ..Default::default()
            }))
            .ok()?;
        Some(Self {
            device,
            queue,
            name: format!("{} ({:?})", info.name, info.backend),
        })
    }

    pub fn entity_gpu(
        &self,
        library: &EntityLibrary,
        capacities: Capacities,
        slots: u32,
    ) -> EntityGpu {
        EntityGpu::new(
            &self.device,
            library,
            capacities,
            slots,
            DrawTargets {
                colors: [
                    wgpu::TextureFormat::Rgba8Unorm,
                    wgpu::TextureFormat::Rgba16Float,
                    wgpu::TextureFormat::Rgba16Float,
                ],
                depth: wgpu::TextureFormat::Depth32Float,
                depth_compare: wgpu::CompareFunction::GreaterEqual,
            },
            &self.queue,
        )
    }

    pub fn run_compute(
        &self,
        entity_gpu: &mut EntityGpu,
        arena: &mut SlotArena,
        frame: &FrameUniform,
    ) {
        let upload = arena.take_upload();
        let mut encoder = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        entity_gpu.upload(&self.device, &self.queue, &mut encoder, upload.records());
        entity_gpu.write_frame(&self.queue, frame, upload.slot_count);
        entity_gpu.encode_compute(&mut encoder, None, None);
        self.queue.submit([encoder.finish()]);
    }

    pub fn read(&self, buffer: &wgpu::Buffer) -> Vec<u8> {
        self.read_copy(|device, encoder| {
            let staging = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("readback"),
                size: buffer.size(),
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, buffer.size());
            staging
        })
    }

    pub fn read_rig(&self, entity_gpu: &EntityGpu, buffer: RigBuffer) -> Vec<u8> {
        self.read_copy(|device, encoder| {
            entity_gpu.encode_copy_for_reading(buffer, device, encoder)
        })
    }

    fn read_copy(
        &self,
        encode: impl FnOnce(&wgpu::Device, &mut wgpu::CommandEncoder) -> wgpu::Buffer,
    ) -> Vec<u8> {
        let mut encoder = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        let staging = encode(&self.device, &mut encoder);
        self.queue.submit([encoder.finish()]);
        let slice = staging.slice(..);
        slice.map_async(wgpu::MapMode::Read, |result| result.unwrap());
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        let bytes = slice.get_mapped_range().unwrap().to_vec();
        staging.unmap();
        bytes
    }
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
