use mcrs_minecraft_render::cull_bindings::cull as cull_bindings;
use mcrs_minecraft_render::terrain_bindings::terrain_view;
use mcrs_minecraft_render_deferred::DeferredFrame;
use mcrs_minecraft_render_fixtures::{COPY_ROW, TestGpu};
use mcrs_minecraft_render_layout::{CameraUniform, SectionDesc};
use wgpu::CommandEncoderDescriptor;
use wgpu::ComputePassDescriptor;
use wgpu::TextureViewDescriptor;
use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindingResource, BlendState, BufferDescriptor,
    BufferUsages, Color, ColorTargetState, ColorWrites, ComputePipeline, ComputePipelineDescriptor,
    Extent3d, LoadOp, MapMode, Operations, PipelineCompilationOptions, PollType,
    RenderPassColorAttachment, RenderPassDescriptor, RenderPipeline, ShaderModuleDescriptor,
    ShaderSource, StoreOp, TexelCopyBufferInfo, TexelCopyBufferLayout, TextureFormat,
    TextureUsages, TextureView,
};

use crate::world_shaders::{cull_defs, wgsl};

const SECTION_SLOTS: u32 = 64;
const CAVE_WORDS: usize = 2;
const COLUMN_STRIDE: usize = 4;
const CAMERA_SECTION: [i32; 3] = [5, 4, -3];

struct Column {
    offset: [i32; 2],
    drawn: bool,
}

struct Run {
    render_distance: u8,
    columns: &'static [Column],
}

const fn column(dx: i32, dz: i32, drawn: bool) -> Column {
    Column {
        offset: [dx, dz],
        drawn,
    }
}

const RUNS: [Run; 3] = [
    Run {
        render_distance: 2,
        columns: &[
            column(0, 0, true),
            column(1, 0, true),
            column(-1, 1, true),
            column(1, -1, true),
            column(2, 0, true),
            column(0, -2, true),
            column(3, 0, false),
            column(-3, 0, false),
            column(0, 3, false),
            column(2, 2, true),
            column(-2, -2, true),
            column(3, 2, false),
            column(2, -3, false),
        ],
    },
    Run {
        render_distance: 5,
        columns: &[
            column(5, 0, true),
            column(4, 4, true),
            column(4, 5, false),
            column(-5, -4, false),
        ],
    },
    Run {
        render_distance: 96,
        columns: &[
            column(0, 0, true),
            column(1, 1, true),
            column(96, 0, true),
            column(0, -96, true),
            column(97, 0, false),
            column(-97, 1, false),
            column(1, 97, false),
            column(68, 68, true),
            column(-68, 68, true),
            column(69, -68, true),
            column(69, 69, false),
            column(-69, -69, false),
            column(300, 0, false),
        ],
    },
];

const HALF_WHITE: &str = "
struct FullscreenVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn fullscreen(@builtin(vertex_index) index: u32) -> FullscreenVertexOutput {
    let uv = vec2<f32>(f32(index >> 1u), f32(index & 1u)) * 2.0;
    var out: FullscreenVertexOutput;
    out.position = vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    out.uv = uv;
    return out;
}

@fragment
fn half_white() -> @location(0) vec4<f32> {
    return vec4<f32>(1.0, 1.0, 1.0, 0.5);
}
";

const WORLD_IMAGE: TextureFormat = TextureFormat::Rgba8Unorm;
const VIEW_TARGET: TextureFormat = TextureFormat::Rgba8UnormSrgb;

fn cull_sections(gpu: &TestGpu) -> ComputePipeline {
    let module = gpu.device.create_shader_module(ShaderModuleDescriptor {
        label: None,
        source: ShaderSource::Wgsl(wgsl("cull", cull_defs(SECTION_SLOTS)).into()),
    });
    gpu.device
        .create_compute_pipeline(&ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &module,
            entry_point: Some("cull_sections"),
            compilation_options: PipelineCompilationOptions {
                zero_initialize_workgroup_memory: true,
                ..Default::default()
            },
            cache: None,
        })
}

fn shown(gpu: &TestGpu, pipeline: &ComputePipeline, run: &Run) -> u64 {
    let mut camera_data = CameraUniform::default();
    camera_data.frustum = [[0.0, 0.0, 0.0, 1.0]; 5];
    camera_data.section = CAMERA_SECTION;
    camera_data.render_distance = u32::from(run.render_distance);
    let mut sections = [SectionDesc::default(); SECTION_SLOTS as usize];
    for (desc, column) in sections.iter_mut().step_by(COLUMN_STRIDE).zip(run.columns) {
        *desc = SectionDesc {
            section: [
                CAMERA_SECTION[0] + column.offset[0],
                0,
                CAMERA_SECTION[2] + column.offset[1],
            ],
            scale: 1,
            face_base: 0,
        };
    }
    let mut cave = [0u32; 2 * CAVE_WORDS];
    cave[..CAVE_WORDS].fill(u32::MAX);

    let camera = gpu.buffer(bytemuck::bytes_of(&camera_data), BufferUsages::UNIFORM);
    let sections = gpu.buffer(bytemuck::cast_slice(&sections), BufferUsages::STORAGE);
    let cave = gpu.buffer(
        bytemuck::cast_slice(&cave),
        BufferUsages::STORAGE | BufferUsages::COPY_SRC,
    );
    let read = gpu.device.create_buffer(&BufferDescriptor {
        label: None,
        size: cave.size(),
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let view = gpu.bind(pipeline, 0, &[(terrain_view::CAMERA, &camera)]);
    let terrain = gpu.bind(
        pipeline,
        1,
        &[
            (cull_bindings::CAVE_VISIBLE, &cave),
            (cull_bindings::SECTIONS, &sections),
        ],
    );
    let mut encoder = gpu
        .device
        .create_command_encoder(&CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &view, &[]);
        pass.set_bind_group(1, &terrain, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&cave, 0, &read, 0, cave.size());
    gpu.queue.submit([encoder.finish()]);
    read.slice(..).map_async(MapMode::Read, |_| {});
    gpu.device.poll(PollType::wait_indefinitely()).unwrap();
    let words: Vec<u32> =
        bytemuck::cast_slice(&read.slice(..).get_mapped_range().unwrap()).to_vec();
    read.unmap();
    u64::from(words[CAVE_WORDS]) | (u64::from(words[CAVE_WORDS + 1]) << 32)
}

fn presented_half_white(gpu: &TestGpu) -> u8 {
    let vertex = gpu.module(HALF_WHITE.to_owned());
    let present = gpu.module(wgsl("present", Vec::new()));
    let blended = gpu.fullscreen_pipeline(
        &vertex,
        &vertex,
        "half_white",
        ColorTargetState {
            format: WORLD_IMAGE,
            blend: Some(BlendState::ALPHA_BLENDING),
            write_mask: ColorWrites::ALL,
        },
    );
    let presented = gpu.fullscreen_pipeline(
        &vertex,
        &present,
        "present",
        ColorTargetState {
            format: VIEW_TARGET,
            blend: None,
            write_mask: ColorWrites::ALL,
        },
    );
    let world = gpu.pixel(WORLD_IMAGE, TextureUsages::TEXTURE_BINDING);
    let world = world.create_view(&TextureViewDescriptor::default());
    let target = gpu.pixel(VIEW_TARGET, TextureUsages::COPY_SRC);
    let target_view = target.create_view(&TextureViewDescriptor::default());
    let group = gpu.device.create_bind_group(&BindGroupDescriptor {
        label: None,
        layout: &presented.get_bind_group_layout(0),
        entries: &[BindGroupEntry {
            binding: DeferredFrame::present_layout().entries[0].binding,
            resource: BindingResource::TextureView(&world),
        }],
    });
    let read = gpu.device.create_buffer(&BufferDescriptor {
        label: None,
        size: u64::from(COPY_ROW),
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = gpu
        .device
        .create_command_encoder(&CommandEncoderDescriptor::default());
    let draw = |encoder: &mut wgpu::CommandEncoder,
                view: &TextureView,
                pipeline: &RenderPipeline,
                group: Option<&BindGroup>| {
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::BLACK),
                    store: StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        if let Some(group) = group {
            pass.set_bind_group(0, group, &[]);
        }
        pass.draw(0..3, 0..1);
    };
    draw(&mut encoder, &world, &blended, None);
    draw(&mut encoder, &target_view, &presented, Some(&group));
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
        Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    gpu.queue.submit([encoder.finish()]);
    read.slice(..).map_async(MapMode::Read, |_| {});
    gpu.device.poll(PollType::wait_indefinitely()).unwrap();
    let red = read.slice(..).get_mapped_range().unwrap()[0];
    read.unmap();
    red
}

#[test]
fn the_section_cull_keeps_a_column_only_inside_the_render_distance() {
    let Some(gpu) = TestGpu::new("render tests") else {
        panic!("no adapter");
    };
    let pipeline = cull_sections(&gpu);
    let mut wrong = Vec::new();
    for run in &RUNS {
        let shown = shown(&gpu, &pipeline, run);
        for (index, column) in run.columns.iter().enumerate() {
            if (shown >> (index * COLUMN_STRIDE)) & 1 != u64::from(column.drawn) {
                wrong.push((run.render_distance, column.offset, column.drawn));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "(r, offset, drawn by the rule) the kernel decided otherwise for: {wrong:?}"
    );
}

#[test]
fn a_blended_draw_mixes_image_values_and_the_present_pass_keeps_them() {
    let Some(gpu) = TestGpu::new("render tests") else {
        panic!("no adapter");
    };
    let red = presented_half_white(&gpu);
    assert!(
        red.abs_diff(128) <= 1,
        "white at half alpha over black shows {red}; the over blend of image values gives 128, \
         a blend in linear light 188"
    );
}
