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

use crate::bindings::{ShadowTextureEntries, ShadowViewEntries};
use crate::shadow::{EntityShadows, MAX_SHADOW_VERTICES, ShadowSettings, ShadowVertex};

const _: () = assert!(SECTION_SIZE == 16);

const SHADOW_VERTEX_BYTES: u64 = size_of::<ShadowVertex>() as u64;
const MAX_SHADOW_BUFFER_BYTES: u64 = MAX_SHADOW_VERTICES as u64 * SHADOW_VERTEX_BYTES;

#[derive(Resource)]
pub(crate) struct ShadowPass {
    view_layout: BindGroupLayoutDescriptor,
    texture_layout: BindGroupLayoutDescriptor,
    pipeline: CachedRenderPipelineId,
    view_buffer: Buffer,
    view_bind_group: Option<BindGroup>,
    linear_sampler: Sampler,
    texture_bind_group: Option<(AssetId<Image>, TextureViewId, BindGroup)>,
    vertex_buffer: Option<Buffer>,
    vertex_capacity: u64,
    vertex_count: u32,
    revision: Option<u64>,
}

fn attribute(format: VertexFormat, offset: u64, shader_location: u32) -> VertexAttribute {
    VertexAttribute {
        format,
        offset,
        shader_location,
    }
}

fn queue_shadow_pipeline(
    view_layout: &BindGroupLayoutDescriptor,
    texture_layout: &BindGroupLayoutDescriptor,
    shader: &Handle<Shader>,
    cache: &PipelineCache,
) -> CachedRenderPipelineId {
    let base = descriptor(
        "entity blob shadow".into(),
        vec![view_layout.clone(), texture_layout.clone()],
        shader,
        "vertex".into(),
        "fragment".into(),
        WORLD_IMAGE_FORMAT,
        Some(BlendState::ALPHA_BLENDING),
    );
    cache.queue_render_pipeline(RenderPipelineDescriptor {
        vertex: VertexState {
            buffers: vec![VertexBufferLayout {
                array_stride: SHADOW_VERTEX_BYTES,
                step_mode: VertexStepMode::Vertex,
                attributes: vec![
                    attribute(VertexFormat::Sint32x3, 0, 0),
                    attribute(VertexFormat::Float32x3, 12, 1),
                    attribute(VertexFormat::Float32x2, 24, 2),
                    attribute(VertexFormat::Float32, 32, 3),
                ],
            }],
            ..base.vertex
        },
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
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

pub(crate) fn init_shadow_pass(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
) {
    let view_layout = ShadowViewEntries::layout();
    let texture_layout = ShadowTextureEntries::layout();
    let shader =
        asset_server.load("embedded://mcrs_minecraft_render_shadow/shaders/entity_shadow.wgsl");
    let pipeline = queue_shadow_pipeline(&view_layout, &texture_layout, &shader, &cache);
    let view_buffer = device.create_buffer(&BufferDescriptor {
        label: Some("entity shadow view"),
        size: TEXT_FRAME_SIZE,
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let linear_sampler = device.create_sampler(&SamplerDescriptor {
        label: Some("entity shadow linear"),
        address_mode_u: AddressMode::ClampToEdge,
        address_mode_v: AddressMode::ClampToEdge,
        address_mode_w: AddressMode::ClampToEdge,
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        mipmap_filter: MipmapFilterMode::Nearest,
        ..SamplerDescriptor::default()
    });
    commands.insert_resource(ShadowPass {
        view_layout,
        texture_layout,
        pipeline,
        view_buffer,
        view_bind_group: None,
        linear_sampler,
        texture_bind_group: None,
        vertex_buffer: None,
        vertex_capacity: 0,
        vertex_count: 0,
        revision: None,
    });
}

fn clamped_vertex_count(len: usize) -> usize {
    len.min(MAX_SHADOW_VERTICES)
}

fn upload_vertex_buffer(
    bytes: &[u8],
    buffer: &mut Option<Buffer>,
    capacity: &mut u64,
    device: &RenderDevice,
    queue: &RenderQueue,
) {
    if bytes.is_empty() {
        return;
    }
    let needed = (bytes.len() as u64).min(MAX_SHADOW_BUFFER_BYTES);
    if buffer.is_none() || *capacity < needed {
        let next_capacity = needed
            .saturating_mul(2)
            .next_power_of_two()
            .clamp(64, MAX_SHADOW_BUFFER_BYTES);
        *buffer = Some(device.create_buffer(&BufferDescriptor {
            label: Some("entity shadow vertices"),
            size: next_capacity,
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
        *capacity = next_capacity;
    }
    if let (Some(gpu_buffer), Some(slice)) = (buffer.as_ref(), bytes.get(..needed as usize)) {
        queue.write_buffer(gpu_buffer, 0, slice);
    }
}

pub(crate) fn prepare_shadows(
    pass: Option<ResMut<ShadowPass>>,
    shadows: Option<Res<EntityShadows>>,
    settings: Option<Res<ShadowSettings>>,
    frame_view: Option<Res<WorldFrameView>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let (Some(mut pass), Some(shadows)) = (pass, shadows) else {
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
    let enabled = settings.is_none_or(|settings| settings.enabled);
    if !enabled {
        pass.vertex_count = 0;
        pass.revision = None;
        return;
    }
    if pass.revision == Some(shadows.revision) {
        return;
    }
    pass.revision = Some(shadows.revision);
    let pass = pass.as_mut();
    let count = clamped_vertex_count(shadows.vertices.len());
    pass.vertex_count = u32::try_from(count).unwrap_or(u32::MAX);
    let vertices = shadows.vertices.get(..count).unwrap_or(&[]);
    upload_vertex_buffer(
        bytemuck::cast_slice(vertices),
        &mut pass.vertex_buffer,
        &mut pass.vertex_capacity,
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
pub(crate) fn prepare_shadow_bind_groups(
    pass: Option<ResMut<ShadowPass>>,
    shadows: Option<Res<EntityShadows>>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
) {
    let (Some(mut pass), Some(shadows)) = (pass, shadows) else {
        return;
    };
    let pass = pass.as_mut();
    if pass.view_bind_group.is_none() {
        let bind_group = device.create_bind_group(
            "entity shadow view",
            &cache.get_bind_group_layout(&pass.view_layout),
            &ShadowViewEntries {
                frame: &pass.view_buffer,
            }
            .entries(),
        );
        pass.view_bind_group = Some(bind_group);
    }
    let Some(handle) = shadows.shadow_texture.as_ref() else {
        pass.texture_bind_group = None;
        return;
    };
    let Some(gpu) = images.get(handle.id()) else {
        pass.texture_bind_group = None;
        return;
    };
    if pass
        .texture_bind_group
        .as_ref()
        .is_some_and(|(id, view_id, _)| *id == handle.id() && *view_id == gpu.texture_view.id())
    {
        return;
    }
    let bind_group = device.create_bind_group(
        "entity shadow texture",
        &cache.get_bind_group_layout(&pass.texture_layout),
        &ShadowTextureEntries {
            shadow_texture: &gpu.texture_view,
            shadow_sampler: &pass.linear_sampler,
        }
        .entries(),
    );
    pass.texture_bind_group = Some((handle.id(), gpu.texture_view.id(), bind_group));
}

pub(crate) fn draw_entity_shadows(
    view: ViewQuery<&ViewDepthStencilTexture>,
    frame: Option<Res<DeferredFrame>>,
    pass: Option<Res<ShadowPass>>,
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (Some(frame), Some(pass)) = (frame, pass) else {
        return;
    };
    if pass.vertex_count == 0 {
        return;
    }
    let (Some(view_group), Some((_, _, texture_group)), Some(buffer), Some(pipeline)) = (
        pass.view_bind_group.as_ref(),
        pass.texture_bind_group.as_ref(),
        pass.vertex_buffer.as_ref(),
        cache.get_render_pipeline(pass.pipeline),
    ) else {
        return;
    };

    let depth = view.into_inner();
    let color_attachments = [Some(loaded(&frame.world))];
    let mut render = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("entity blob shadows"),
        color_attachments: &color_attachments,
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    render.set_render_pipeline(pipeline);
    render.set_bind_group(0, view_group, &[]);
    render.set_bind_group(1, texture_group, &[]);
    render.set_vertex_buffer(0, buffer.slice(..));
    render.draw(0..pass.vertex_count, 0..1);
}

#[cfg(test)]
mod tests {
    use naga::back::glsl;
    use naga::valid::{Capabilities, ValidationFlags, Validator};

    use crate::bindings::{ShadowTextureEntries, ShadowViewEntries};

    const SHADOW_WGSL: &str = include_str!("shaders/entity_shadow.wgsl");

    const ES_310_BUILTINS: [&str; 6] = [
        "bitfieldExtract",
        "bitfieldInsert",
        "bitfieldReverse",
        "bitCount",
        "findLSB",
        "findMSB",
    ];

    #[test]
    fn entity_shadow_shader_validates_for_webgpu_and_webgl2() {
        let module = naga::front::wgsl::parse_str(SHADOW_WGSL)
            .unwrap_or_else(|error| panic!("entity_shadow parses: {error}"));
        let info = Validator::new(ValidationFlags::all(), Capabilities::default())
            .validate(&module)
            .unwrap_or_else(|error| panic!("entity_shadow validates: {error:?}"));
        assert!(
            !module.entry_points.is_empty(),
            "entity_shadow must define entry points"
        );

        let mut actual: Vec<(u32, u32)> = module
            .global_variables
            .iter()
            .filter_map(|(_, var)| var.binding.map(|binding| (binding.group, binding.binding)))
            .collect();
        actual.sort_unstable();
        let mut expected = vec![
            (0, ShadowViewEntries::FRAME),
            (1, ShadowTextureEntries::SHADOW_TEXTURE),
            (1, ShadowTextureEntries::SHADOW_SAMPLER),
        ];
        expected.sort_unstable();
        assert_eq!(actual, expected, "entity_shadow resource bindings mismatch");
        assert_eq!(
            crate::pass::clamped_vertex_count(crate::shadow::MAX_SHADOW_VERTICES + 1024),
            crate::shadow::MAX_SHADOW_VERTICES
        );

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
            .unwrap_or_else(|error| panic!("entity_shadow {} for WebGL2: {error}", entry.name));
            for builtin in ES_310_BUILTINS {
                assert!(
                    !out.contains(builtin),
                    "entity_shadow {} calls {builtin}, unsupported in WebGL2",
                    entry.name
                );
            }
        }
    }
}
