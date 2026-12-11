use futures_lite::future::block_on;
use wgpu::util::{BufferInitDescriptor, DeviceExt};
use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, Buffer, BufferDescriptor, BufferUsages,
    ColorTargetState, CommandEncoderDescriptor, ComputePipeline, Device, DeviceDescriptor,
    Extent3d, FragmentState, Instance, InstanceDescriptor, MapMode, MultisampleState,
    PipelineCompilationOptions, PollType, PowerPreference, PrimitiveState, Queue, RenderPipeline,
    RenderPipelineDescriptor, RequestAdapterOptions, ShaderModule, ShaderModuleDescriptor,
    ShaderSource, TexelCopyBufferInfo, TexelCopyBufferLayout, Texture, TextureDescriptor,
    TextureDimension, TextureFormat, TextureUsages, VertexState,
};

pub const COPY_ROW: u32 = 256;

pub struct TestGpu {
    pub device: Device,
    pub queue: Queue,
}

impl TestGpu {
    #[must_use]
    pub fn new(label: &str) -> Option<Self> {
        let instance = Instance::new(InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..InstanceDescriptor::new_without_display_handle()
        });
        let adapter = block_on(instance.request_adapter(&RequestAdapterOptions {
            power_preference: PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .ok()?;
        let (device, queue) = block_on(adapter.request_device(&DeviceDescriptor {
            label: Some(label),
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .ok()?;
        Some(Self { device, queue })
    }

    #[must_use]
    pub fn buffer(&self, contents: &[u8], usage: BufferUsages) -> Buffer {
        self.device.create_buffer_init(&BufferInitDescriptor {
            label: None,
            contents,
            usage,
        })
    }

    #[must_use]
    pub fn bind(
        &self,
        pipeline: &ComputePipeline,
        group: u32,
        entries: &[(u32, &Buffer)],
    ) -> BindGroup {
        let entries: Vec<BindGroupEntry<'_>> = entries
            .iter()
            .map(|&(binding, buffer)| BindGroupEntry {
                binding,
                resource: buffer.as_entire_binding(),
            })
            .collect();
        self.device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(group),
            entries: &entries,
        })
    }

    #[must_use]
    pub fn module(&self, source: String) -> ShaderModule {
        self.device.create_shader_module(ShaderModuleDescriptor {
            label: None,
            source: ShaderSource::Wgsl(source.into()),
        })
    }

    #[must_use]
    pub fn fullscreen_pipeline(
        &self,
        vertex: &ShaderModule,
        fragment: &ShaderModule,
        entry: &str,
        target: ColorTargetState,
    ) -> RenderPipeline {
        self.device
            .create_render_pipeline(&RenderPipelineDescriptor {
                label: None,
                layout: None,
                vertex: VertexState {
                    module: vertex,
                    entry_point: Some("fullscreen"),
                    compilation_options: PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                primitive: PrimitiveState::default(),
                depth_stencil: None,
                multisample: MultisampleState::default(),
                fragment: Some(FragmentState {
                    module: fragment,
                    entry_point: Some(entry),
                    compilation_options: PipelineCompilationOptions::default(),
                    targets: &[Some(target)],
                }),
                multiview_mask: None,
                cache: None,
            })
    }

    #[must_use]
    pub fn pixel(&self, format: TextureFormat, usage: TextureUsages) -> Texture {
        self.device.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: usage | TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
    }

    #[must_use]
    pub fn square_texture(
        &self,
        layers: u32,
        side: u32,
        texels: &[u8],
        usage: TextureUsages,
    ) -> Texture {
        let texture = self.device.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: layers,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: usage | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        if !texels.is_empty() {
            self.queue.write_texture(
                texture.as_image_copy(),
                texels,
                TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * side),
                    rows_per_image: Some(side),
                },
                texture.size(),
            );
        }
        texture
    }

    #[must_use]
    pub fn read_pixels(&self, target: &Texture) -> Option<Vec<[u8; 4]>> {
        let size = target.size();
        let read = self.device.create_buffer(&BufferDescriptor {
            label: None,
            size: u64::from(COPY_ROW * size.height),
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &read,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(COPY_ROW),
                    rows_per_image: None,
                },
            },
            size,
        );
        self.queue.submit([encoder.finish()]);
        read.slice(..).map_async(MapMode::Read, |_| {});
        self.device.poll(PollType::wait_indefinitely()).ok()?;
        let bytes = read.slice(..).get_mapped_range().ok()?.to_vec();
        read.unmap();
        let width = size.width as usize;
        let pixels = bytes
            .chunks(COPY_ROW as usize)
            .flat_map(|row| row.as_chunks::<4>().0.iter().take(width).copied())
            .collect();
        Some(pixels)
    }
}
