use std::ops::Range;

use bevy::core_pipeline::core_3d::CORE_3D_DEPTH_FORMAT;
use bevy::mesh::VertexBufferLayout;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::view::ViewDepthStencilTexture;
use bevy::shader::Shader;

use mcrs_minecraft_mesh_format::pack::SECTION_SIZE;
use mcrs_minecraft_render_deferred::{DeferredFrame, loaded};
use mcrs_minecraft_render_format::{DEPTH_COMPARE, WORLD_IMAGE_FORMAT};
use mcrs_minecraft_render_frame::{WorldFrameView, descriptor};
use mcrs_minecraft_render_layout::{TEXT_FRAME_SIZE, TextFrame};

use crate::bindings::{CrackTextureEntries, OverlayViewEntries};
use crate::geometry::{CrackVertex, OutlineVertex, append_outline_vertices, crack_quads};
use crate::overlay_state::{BlockOverlay, DESTROY_STAGE_COUNT};

const _: () = assert!(SECTION_SIZE == 16);

const OUTLINE_VERTEX_BYTES: u64 = size_of::<OutlineVertex>() as u64;
const CRACK_VERTEX_BYTES: u64 = size_of::<CrackVertex>() as u64;

const CRACK_BLEND: BlendState = BlendState {
    color: BlendComponent {
        src_factor: BlendFactor::Dst,
        dst_factor: BlendFactor::Zero,
        operation: BlendOperation::Add,
    },
    alpha: BlendComponent {
        src_factor: BlendFactor::Zero,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::Add,
    },
};

#[derive(Resource)]
pub(crate) struct OverlayPass {
    view_layout: BindGroupLayoutDescriptor,
    crack_texture_layout: BindGroupLayoutDescriptor,
    outline_pipeline: CachedRenderPipelineId,
    crack_pipeline: CachedRenderPipelineId,
    view_buffer: Buffer,
    view_bind_group: Option<BindGroup>,
    nearest_sampler: Sampler,
    stage_bind_groups: [Option<(AssetId<Image>, TextureViewId, BindGroup)>; DESTROY_STAGE_COUNT],
    outline_buffer: Option<Buffer>,
    outline_capacity: u64,
    outline_count: u32,
    outline_scratch: Vec<OutlineVertex>,
    crack_buffer: Option<Buffer>,
    crack_capacity: u64,
    crack_ranges: [Range<u32>; DESTROY_STAGE_COUNT],
    crack_scratch: Vec<CrackVertex>,
    revision: Option<u64>,
}

fn attribute(format: VertexFormat, offset: u64, shader_location: u32) -> VertexAttribute {
    VertexAttribute {
        format,
        offset,
        shader_location,
    }
}

fn queue_outline_pipeline(
    view_layout: &BindGroupLayoutDescriptor,
    shader: &Handle<Shader>,
    cache: &PipelineCache,
) -> CachedRenderPipelineId {
    let base = descriptor(
        "block selection outline".into(),
        vec![view_layout.clone()],
        shader,
        "vertex".into(),
        "fragment".into(),
        WORLD_IMAGE_FORMAT,
        Some(BlendState::ALPHA_BLENDING),
    );
    cache.queue_render_pipeline(RenderPipelineDescriptor {
        vertex: VertexState {
            buffers: vec![VertexBufferLayout {
                array_stride: OUTLINE_VERTEX_BYTES,
                step_mode: VertexStepMode::Vertex,
                attributes: vec![
                    attribute(VertexFormat::Sint32x3, 0, 0),
                    attribute(VertexFormat::Float32x3, 12, 1),
                ],
            }],
            ..base.vertex
        },
        primitive: PrimitiveState {
            topology: PrimitiveTopology::LineList,
            cull_mode: None,
            ..default()
        },
        depth_stencil: Some(DepthStencilState {
            format: CORE_3D_DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(DEPTH_COMPARE),
            stencil: default(),
            bias: default(),
        }),
        ..base
    })
}

fn queue_crack_pipeline(
    view_layout: &BindGroupLayoutDescriptor,
    texture_layout: &BindGroupLayoutDescriptor,
    shader: &Handle<Shader>,
    cache: &PipelineCache,
) -> CachedRenderPipelineId {
    let base = descriptor(
        "block destroy cracks".into(),
        vec![view_layout.clone(), texture_layout.clone()],
        shader,
        "vertex".into(),
        "fragment".into(),
        WORLD_IMAGE_FORMAT,
        Some(CRACK_BLEND),
    );
    cache.queue_render_pipeline(RenderPipelineDescriptor {
        vertex: VertexState {
            buffers: vec![VertexBufferLayout {
                array_stride: CRACK_VERTEX_BYTES,
                step_mode: VertexStepMode::Vertex,
                attributes: vec![
                    attribute(VertexFormat::Sint32x3, 0, 0),
                    attribute(VertexFormat::Float32x3, 12, 1),
                    attribute(VertexFormat::Float32x2, 24, 2),
                ],
            }],
            ..base.vertex
        },
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            cull_mode: Some(Face::Back),
            ..default()
        },
        depth_stencil: Some(DepthStencilState {
            format: CORE_3D_DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(DEPTH_COMPARE),
            stencil: default(),
            bias: default(),
        }),
        ..base
    })
}

pub(crate) fn init_pass(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
) {
    let view_layout = OverlayViewEntries::layout();
    let crack_texture_layout = CrackTextureEntries::layout();
    let outline_shader =
        asset_server.load("embedded://mcrs_minecraft_render_overlay/shaders/block_outline.wgsl");
    let crack_shader =
        asset_server.load("embedded://mcrs_minecraft_render_overlay/shaders/block_crack.wgsl");
    let outline_pipeline = queue_outline_pipeline(&view_layout, &outline_shader, &cache);
    let crack_pipeline =
        queue_crack_pipeline(&view_layout, &crack_texture_layout, &crack_shader, &cache);
    let view_buffer = device.create_buffer(&BufferDescriptor {
        label: Some("block overlay view"),
        size: TEXT_FRAME_SIZE,
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let nearest_sampler = device.create_sampler(&SamplerDescriptor {
        label: Some("block crack nearest"),
        address_mode_u: AddressMode::ClampToEdge,
        address_mode_v: AddressMode::ClampToEdge,
        address_mode_w: AddressMode::ClampToEdge,
        mag_filter: FilterMode::Nearest,
        min_filter: FilterMode::Nearest,
        mipmap_filter: MipmapFilterMode::Nearest,
        ..SamplerDescriptor::default()
    });
    commands.insert_resource(OverlayPass {
        view_layout,
        crack_texture_layout,
        outline_pipeline,
        crack_pipeline,
        view_buffer,
        view_bind_group: None,
        nearest_sampler,
        stage_bind_groups: std::array::from_fn(|_| None),
        outline_buffer: None,
        outline_capacity: 0,
        outline_count: 0,
        outline_scratch: Vec::new(),
        crack_buffer: None,
        crack_capacity: 0,
        crack_ranges: std::array::from_fn(|_| 0..0),
        crack_scratch: Vec::new(),
        revision: None,
    });
}

fn upload_vertex_buffer(
    label: &'static str,
    bytes: &[u8],
    buffer: &mut Option<Buffer>,
    capacity: &mut u64,
    device: &RenderDevice,
    queue: &RenderQueue,
) {
    if bytes.is_empty() {
        return;
    }
    let needed = bytes.len() as u64;
    if buffer.is_none() || *capacity < needed {
        let next_capacity = needed.saturating_mul(2).next_power_of_two().max(64);
        *buffer = Some(device.create_buffer(&BufferDescriptor {
            label: Some(label),
            size: next_capacity,
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
        *capacity = next_capacity;
    }
    if let Some(gpu_buffer) = buffer.as_ref() {
        queue.write_buffer(gpu_buffer, 0, bytes);
    }
}

pub(crate) fn prepare(
    pass: Option<ResMut<OverlayPass>>,
    overlay: Option<Res<BlockOverlay>>,
    frame_view: Option<Res<WorldFrameView>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let (Some(mut pass), Some(overlay)) = (pass, overlay) else {
        return;
    };
    if let Some(WorldFrameView(frame_view)) = frame_view.as_deref() {
        queue.write_buffer(
            &pass.view_buffer,
            0,
            bytemuck::bytes_of(&TextFrame {
                clip_from_relative: frame_view.clip_from_relative.to_cols_array(),
                section: frame_view.camera_section.to_array(),
                _pad_76: 0,
            }),
        );
    }
    if pass.revision == Some(overlay.revision) {
        return;
    }
    pass.revision = Some(overlay.revision);

    let pass = pass.as_mut();
    pass.outline_scratch.clear();
    if let Some(selection) = overlay.selection.as_ref() {
        append_outline_vertices(selection.pos, &selection.boxes, &mut pass.outline_scratch);
    }
    pass.outline_count = u32::try_from(pass.outline_scratch.len()).unwrap_or(u32::MAX);
    upload_vertex_buffer(
        "block outline vertices",
        bytemuck::cast_slice(&pass.outline_scratch),
        &mut pass.outline_buffer,
        &mut pass.outline_capacity,
        &device,
        &queue,
    );

    pass.crack_scratch.clear();
    for (stage_index, range) in pass.crack_ranges.iter_mut().enumerate() {
        let start = u32::try_from(pass.crack_scratch.len()).unwrap_or(u32::MAX);
        for crack in &overlay.cracks {
            if usize::from(crack.stage) == stage_index {
                crack_quads(crack.pos, &crack.boxes, &mut pass.crack_scratch);
            }
        }
        let end = u32::try_from(pass.crack_scratch.len()).unwrap_or(u32::MAX);
        *range = start..end;
    }
    upload_vertex_buffer(
        "block crack vertices",
        bytemuck::cast_slice(&pass.crack_scratch),
        &mut pass.crack_buffer,
        &mut pass.crack_capacity,
        &device,
        &queue,
    );
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::missed_set_if_neq,
        reason = "each cached bind group is written only when missing or stale"
    )
)]
pub(crate) fn prepare_bind_groups(
    pass: Option<ResMut<OverlayPass>>,
    overlay: Option<Res<BlockOverlay>>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
) {
    let (Some(mut pass), Some(overlay)) = (pass, overlay) else {
        return;
    };
    let pass = pass.as_mut();
    if pass.view_bind_group.is_none() {
        let bind_group = device.create_bind_group(
            "block overlay view",
            &cache.get_bind_group_layout(&pass.view_layout),
            &OverlayViewEntries {
                frame: &pass.view_buffer,
            }
            .entries(),
        );
        pass.view_bind_group = Some(bind_group);
    }
    let texture_layout = cache.get_bind_group_layout(&pass.crack_texture_layout);
    for (slot, handle) in pass
        .stage_bind_groups
        .iter_mut()
        .zip(overlay.destroy_stages.iter())
    {
        let Some(handle) = handle else {
            *slot = None;
            continue;
        };
        let Some(gpu) = images.get(handle.id()) else {
            *slot = None;
            continue;
        };
        if slot
            .as_ref()
            .is_some_and(|(id, view_id, _)| *id == handle.id() && *view_id == gpu.texture_view.id())
        {
            continue;
        }
        let bind_group = device.create_bind_group(
            "block crack texture",
            &texture_layout,
            &CrackTextureEntries {
                crack_texture: &gpu.texture_view,
                crack_sampler: &pass.nearest_sampler,
            }
            .entries(),
        );
        *slot = Some((handle.id(), gpu.texture_view.id(), bind_group));
    }
}

pub(crate) fn draw_block_overlay(
    view: ViewQuery<&ViewDepthStencilTexture>,
    frame: Option<Res<DeferredFrame>>,
    pass: Option<Res<OverlayPass>>,
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (Some(frame), Some(pass)) = (frame, pass) else {
        return;
    };
    let Some(view_group) = pass.view_bind_group.as_ref() else {
        return;
    };
    let has_outline = pass.outline_count > 0
        && pass.outline_buffer.is_some()
        && cache.get_render_pipeline(pass.outline_pipeline).is_some();
    let has_cracks = pass.crack_buffer.is_some()
        && cache.get_render_pipeline(pass.crack_pipeline).is_some()
        && pass
            .crack_ranges
            .iter()
            .zip(pass.stage_bind_groups.iter())
            .any(|(range, bind)| !range.is_empty() && bind.is_some());
    if !has_outline && !has_cracks {
        return;
    }

    let depth = view.into_inner();
    let color_attachments = [Some(loaded(&frame.world))];
    let mut render = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("block overlay"),
        color_attachments: &color_attachments,
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    render.set_bind_group(0, view_group, &[]);

    if has_cracks
        && let (Some(pipeline), Some(buffer)) = (
            cache.get_render_pipeline(pass.crack_pipeline),
            pass.crack_buffer.as_ref(),
        )
    {
        render.set_render_pipeline(pipeline);
        render.set_vertex_buffer(0, buffer.slice(..));
        for (range, bind) in pass.crack_ranges.iter().zip(pass.stage_bind_groups.iter()) {
            if let Some((_, _, texture_group)) = bind
                && !range.is_empty()
            {
                render.set_bind_group(1, texture_group, &[]);
                render.draw(range.clone(), 0..1);
            }
        }
    }

    if has_outline
        && let (Some(pipeline), Some(buffer)) = (
            cache.get_render_pipeline(pass.outline_pipeline),
            pass.outline_buffer.as_ref(),
        )
    {
        render.set_render_pipeline(pipeline);
        render.set_vertex_buffer(0, buffer.slice(..));
        render.draw(0..pass.outline_count, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use naga::back::glsl;
    use naga::valid::{Capabilities, ValidationFlags, Validator};

    use crate::bindings::{CrackTextureEntries, OverlayViewEntries};

    const OUTLINE_WGSL: &str = include_str!("shaders/block_outline.wgsl");
    const CRACK_WGSL: &str = include_str!("shaders/block_crack.wgsl");

    const ES_310_BUILTINS: [&str; 6] = [
        "bitfieldExtract",
        "bitfieldInsert",
        "bitfieldReverse",
        "bitCount",
        "findLSB",
        "findMSB",
    ];

    fn validate_shader(label: &str, source: &str, expected_bindings: &[(u32, u32)]) {
        let module = naga::front::wgsl::parse_str(source)
            .unwrap_or_else(|error| panic!("{label} parses: {error}"));
        let info = Validator::new(ValidationFlags::all(), Capabilities::default())
            .validate(&module)
            .unwrap_or_else(|error| panic!("{label} validates: {error:?}"));

        let mut actual: Vec<(u32, u32)> = module
            .global_variables
            .iter()
            .filter_map(|(_, var)| var.binding.map(|binding| (binding.group, binding.binding)))
            .collect();
        actual.sort_unstable();
        let mut expected = expected_bindings.to_vec();
        expected.sort_unstable();
        assert_eq!(actual, expected, "{label} resource bindings mismatch");

        let options = glsl::Options {
            version: glsl::Version::Embedded {
                version: 300,
                is_webgl: true,
            },
            ..glsl::Options::default()
        };
        for entry in &module.entry_points {
            let pipeline = glsl::PipelineOptions {
                shader_stage: entry.stage,
                entry_point: entry.name.clone(),
                multiview: None,
            };
            let mut out = String::new();
            glsl::Writer::new(
                &mut out,
                &module,
                &info,
                &options,
                &pipeline,
                naga::proc::BoundsCheckPolicies::default(),
            )
            .and_then(|mut writer| writer.write())
            .unwrap_or_else(|error| panic!("{label} {} for WebGL2: {error}", entry.name));
            for builtin in ES_310_BUILTINS {
                assert!(
                    !out.contains(builtin),
                    "{label} {} calls {builtin}, unsupported in WebGL2",
                    entry.name
                );
            }
        }
    }

    #[test]
    fn overlay_shaders_validate_for_webgpu_and_webgl2() {
        validate_shader(
            "block_outline",
            OUTLINE_WGSL,
            &[(0, OverlayViewEntries::FRAME)],
        );
        validate_shader(
            "block_crack",
            CRACK_WGSL,
            &[
                (0, OverlayViewEntries::FRAME),
                (1, CrackTextureEntries::CRACK_TEXTURE),
                (1, CrackTextureEntries::CRACK_SAMPLER),
            ],
        );
    }
}
