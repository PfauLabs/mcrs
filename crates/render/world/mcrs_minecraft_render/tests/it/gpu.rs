use mcrs_minecraft_render_deferred::DeferredFrame;
use mcrs_minecraft_render_fixtures::{COPY_ROW, TestGpu};
use wgpu::CommandEncoderDescriptor;
use wgpu::TextureViewDescriptor;
use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindingResource, BlendState, BufferDescriptor,
    BufferUsages, Color, ColorTargetState, ColorWrites, Extent3d, LoadOp, MapMode, Operations,
    PollType, RenderPassColorAttachment, RenderPassDescriptor, RenderPipeline, StoreOp,
    TexelCopyBufferInfo, TexelCopyBufferLayout, TextureFormat, TextureUsages, TextureView,
};

use crate::world_shaders::wgsl;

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
