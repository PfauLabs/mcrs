use std::ops::Range;

use bevy::core_pipeline::core_3d::CORE_3D_DEPTH_FORMAT;
use bevy::mesh::VertexBufferLayout;
use bevy::prelude::*;
use bevy::render::Extract;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::view::{ExtractedView, ViewDepthStencilTexture};
use bevy::shader::Shader;

use mcrs_minecraft_mesh_format::pack::{MAX_SPRITE_ARRAYS, SECTION_SIZE};
use mcrs_minecraft_render_deferred::{DeferredFrame, loaded};
use mcrs_minecraft_render_format::{DEPTH_COMPARE, WORLD_IMAGE_FORMAT};
use mcrs_minecraft_render_frame::{WorldFrameView, descriptor, uniform_buffer};
use mcrs_minecraft_render_sprites::Sprites;

use crate::bindings::{
    PARTICLE_FRAME_SIZE, ParticleFrameEntries, ParticleFrameUniform, ParticleTextureEntries,
    TerrainAtlasEntries,
};
use crate::pool::{MAX_PARTICLES, Particle, ParticleKind, ParticlePool};
use crate::textures::{PARTICLE_TEXTURE_COUNT, ParticleTexture, ParticleTextures};

const _: () = assert!(MAX_SPRITE_ARRAYS == 4);
const _: () = assert!(SECTION_SIZE == 16);

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct ParticleInstance {
    pub relative_pos: [f32; 3],
    pub size: f32,
    pub uv_rect: [f32; 4],
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct BlockChipInstance {
    pub relative_pos: [f32; 3],
    pub size: f32,
    pub uv_rect: [f32; 4],
    pub color: [f32; 4],
    pub atlas_info: [u32; 2],
    pub _pad: [u32; 2],
}

const PARTICLE_INSTANCE_BYTES: u64 = size_of::<ParticleInstance>() as u64;
const BLOCK_CHIP_INSTANCE_BYTES: u64 = size_of::<BlockChipInstance>() as u64;
const MAX_SPRITE_BUFFER_BYTES: u64 = MAX_PARTICLES as u64 * PARTICLE_INSTANCE_BYTES;
const MAX_CHIP_BUFFER_BYTES: u64 = MAX_PARTICLES as u64 * BLOCK_CHIP_INSTANCE_BYTES;

#[derive(Resource, Clone, Default)]
pub(crate) struct ExtractedParticles {
    pub particles: Vec<Particle>,
    pub texture_ids: [Option<AssetId<Image>>; PARTICLE_TEXTURE_COUNT],
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::ungated_system,
        reason = "particle positions and lifetimes advance every active frame"
    )
)]
pub(crate) fn extract_particles(
    mut commands: Commands,
    pool: Extract<Option<Res<ParticlePool>>>,
    textures: Extract<Option<Res<ParticleTextures>>>,
    existing: Option<ResMut<ExtractedParticles>>,
) {
    let particles = pool
        .as_ref()
        .map_or_else(Vec::new, |pool| pool.particles().to_vec());
    let texture_ids = textures
        .as_ref()
        .map_or([None; PARTICLE_TEXTURE_COUNT], |textures| {
            std::array::from_fn(|index| {
                textures
                    .handles
                    .get(index)
                    .and_then(|slot| slot.as_ref().map(Handle::id))
            })
        });
    match existing {
        Some(mut extracted) => {
            extracted.particles = particles;
            extracted.texture_ids = texture_ids;
        }
        None => commands.insert_resource(ExtractedParticles {
            particles,
            texture_ids,
        }),
    }
}

#[derive(Resource)]
pub(crate) struct ParticlePass {
    frame_layout: BindGroupLayoutDescriptor,
    texture_layout: BindGroupLayoutDescriptor,
    atlas_layout: BindGroupLayoutDescriptor,
    sprite_pipeline: CachedRenderPipelineId,
    chip_pipeline: CachedRenderPipelineId,
    frame_buffer: Buffer,
    frame_bind_group: Option<BindGroup>,
    nearest_sampler: Sampler,
    texture_bind_groups:
        [Option<(AssetId<Image>, TextureViewId, BindGroup)>; PARTICLE_TEXTURE_COUNT],
    atlas_bind_group: Option<([TextureViewId; MAX_SPRITE_ARRAYS], BindGroup)>,
    sprite_buffer: Option<Buffer>,
    sprite_capacity: u64,
    sprite_ranges: [Range<u32>; PARTICLE_TEXTURE_COUNT],
    sprite_buckets: [Vec<ParticleInstance>; PARTICLE_TEXTURE_COUNT],
    sprite_scratch: Vec<ParticleInstance>,
    chip_buffer: Option<Buffer>,
    chip_capacity: u64,
    chip_count: u32,
    chip_scratch: Vec<BlockChipInstance>,
}

fn attribute(format: VertexFormat, offset: u64, shader_location: u32) -> VertexAttribute {
    VertexAttribute {
        format,
        offset,
        shader_location,
    }
}

fn queue_sprite_pipeline(
    frame_layout: &BindGroupLayoutDescriptor,
    texture_layout: &BindGroupLayoutDescriptor,
    shader: &Handle<Shader>,
    cache: &PipelineCache,
) -> CachedRenderPipelineId {
    let base = descriptor(
        "world particles".into(),
        vec![frame_layout.clone(), texture_layout.clone()],
        shader,
        "vertex".into(),
        "fragment".into(),
        WORLD_IMAGE_FORMAT,
        Some(BlendState::ALPHA_BLENDING),
    );
    cache.queue_render_pipeline(RenderPipelineDescriptor {
        vertex: VertexState {
            buffers: vec![VertexBufferLayout {
                array_stride: PARTICLE_INSTANCE_BYTES,
                step_mode: VertexStepMode::Instance,
                attributes: vec![
                    attribute(VertexFormat::Float32x3, 0, 0),
                    attribute(VertexFormat::Float32, 12, 1),
                    attribute(VertexFormat::Float32x4, 16, 2),
                    attribute(VertexFormat::Float32x4, 32, 3),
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

fn queue_chip_pipeline(
    frame_layout: &BindGroupLayoutDescriptor,
    atlas_layout: &BindGroupLayoutDescriptor,
    shader: &Handle<Shader>,
    cache: &PipelineCache,
) -> CachedRenderPipelineId {
    let base = descriptor(
        "world block chip particles".into(),
        vec![frame_layout.clone(), atlas_layout.clone()],
        shader,
        "vertex".into(),
        "fragment".into(),
        WORLD_IMAGE_FORMAT,
        Some(BlendState::ALPHA_BLENDING),
    );
    cache.queue_render_pipeline(RenderPipelineDescriptor {
        vertex: VertexState {
            buffers: vec![VertexBufferLayout {
                array_stride: BLOCK_CHIP_INSTANCE_BYTES,
                step_mode: VertexStepMode::Instance,
                attributes: vec![
                    attribute(VertexFormat::Float32x3, 0, 0),
                    attribute(VertexFormat::Float32, 12, 1),
                    attribute(VertexFormat::Float32x4, 16, 2),
                    attribute(VertexFormat::Float32x4, 32, 3),
                    attribute(VertexFormat::Uint32x2, 48, 4),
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

pub(crate) fn init_particle_pass(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
) {
    let frame_layout = ParticleFrameEntries::layout();
    let texture_layout = ParticleTextureEntries::layout();
    let atlas_layout = TerrainAtlasEntries::layout();
    let sprite_shader =
        asset_server.load("embedded://mcrs_minecraft_render_particles/shaders/particles.wgsl");
    let chip_shader =
        asset_server.load("embedded://mcrs_minecraft_render_particles/shaders/block_chips.wgsl");
    let sprite_pipeline =
        queue_sprite_pipeline(&frame_layout, &texture_layout, &sprite_shader, &cache);
    let chip_pipeline = queue_chip_pipeline(&frame_layout, &atlas_layout, &chip_shader, &cache);
    let frame_buffer = uniform_buffer("particle frame", PARTICLE_FRAME_SIZE, &device);
    let nearest_sampler = device.create_sampler(&SamplerDescriptor {
        label: Some("particle nearest"),
        address_mode_u: AddressMode::ClampToEdge,
        address_mode_v: AddressMode::ClampToEdge,
        address_mode_w: AddressMode::ClampToEdge,
        mag_filter: FilterMode::Nearest,
        min_filter: FilterMode::Nearest,
        mipmap_filter: MipmapFilterMode::Nearest,
        ..SamplerDescriptor::default()
    });
    commands.insert_resource(ParticlePass {
        frame_layout,
        texture_layout,
        atlas_layout,
        sprite_pipeline,
        chip_pipeline,
        frame_buffer,
        frame_bind_group: None,
        nearest_sampler,
        texture_bind_groups: std::array::from_fn(|_| None),
        atlas_bind_group: None,
        sprite_buffer: None,
        sprite_capacity: 0,
        sprite_ranges: std::array::from_fn(|_| 0..0),
        sprite_buckets: std::array::from_fn(|_| Vec::new()),
        sprite_scratch: Vec::new(),
        chip_buffer: None,
        chip_capacity: 0,
        chip_count: 0,
        chip_scratch: Vec::new(),
    });
}

fn upload_instance_buffer(
    label: &'static str,
    bytes: &[u8],
    max_bytes: u64,
    buffer: &mut Option<Buffer>,
    capacity: &mut u64,
    device: &RenderDevice,
    queue: &RenderQueue,
) {
    if bytes.is_empty() {
        return;
    }
    let clamped = (bytes.len() as u64).min(max_bytes);
    if buffer.is_none() || *capacity < clamped {
        let next_capacity = clamped
            .saturating_mul(2)
            .next_power_of_two()
            .clamp(64, max_bytes);
        *buffer = Some(device.create_buffer(&BufferDescriptor {
            label: Some(label),
            size: next_capacity,
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
        *capacity = next_capacity;
    }
    if let (Some(gpu_buffer), Some(slice)) = (buffer.as_ref(), bytes.get(..clamped as usize)) {
        queue.write_buffer(gpu_buffer, 0, slice);
    }
}

pub(crate) fn prepare_particles(
    pass: Option<ResMut<ParticlePass>>,
    extracted: Option<Res<ExtractedParticles>>,
    frame_view: Option<Res<WorldFrameView>>,
    views: Query<&ExtractedView, With<Camera3d>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let (Some(mut pass), Some(extracted)) = (pass, extracted) else {
        return;
    };
    let Some(WorldFrameView(view_data)) = frame_view.as_deref() else {
        return;
    };
    let rotation = views
        .iter()
        .next()
        .map_or(Quat::IDENTITY, |view| view.world_from_view.rotation());
    let right = rotation * Vec3::X;
    let up = rotation * Vec3::Y;
    let uniform = ParticleFrameUniform {
        clip_from_relative: view_data.clip_from_relative.to_cols_array(),
        camera_right: [right.x, right.y, right.z, 0.0],
        camera_up: [up.x, up.y, up.z, 0.0],
    };
    queue.write_buffer(&pass.frame_buffer, 0, bytemuck::bytes_of(&uniform));

    let pass = pass.as_mut();
    for bucket in &mut pass.sprite_buckets {
        bucket.clear();
    }
    pass.chip_scratch.clear();
    let section_origin = view_data.camera_section.as_dvec3() * SECTION_SIZE as f64;

    for particle in extracted.particles.iter().take(MAX_PARTICLES) {
        let relative = (particle.pos - section_origin).as_vec3().to_array();
        let shade = particle.light.clamp(0.05, 1.0);
        let color = [
            particle.color[0] * shade,
            particle.color[1] * shade,
            particle.color[2] * shade,
            particle.alpha,
        ];
        match particle.kind {
            ParticleKind::BlockChip {
                atlas_array,
                atlas_layer,
                uv_min,
                uv_max,
            } => {
                pass.chip_scratch.push(BlockChipInstance {
                    relative_pos: relative,
                    size: particle.size,
                    uv_rect: [uv_min[0], uv_min[1], uv_max[0], uv_max[1]],
                    color,
                    atlas_info: [u32::from(atlas_array), u32::from(atlas_layer)],
                    _pad: [0, 0],
                });
            }
            kind => {
                if let Some(tex) =
                    ParticleTexture::for_particle(kind, particle.age, particle.lifetime)
                    && let Some(bucket) = pass.sprite_buckets.get_mut(tex.index())
                {
                    bucket.push(ParticleInstance {
                        relative_pos: relative,
                        size: particle.size,
                        uv_rect: [0.0, 0.0, 1.0, 1.0],
                        color,
                    });
                }
            }
        }
    }

    pass.sprite_scratch.clear();
    for (range, bucket) in pass
        .sprite_ranges
        .iter_mut()
        .zip(pass.sprite_buckets.iter())
    {
        let start = u32::try_from(pass.sprite_scratch.len()).unwrap_or(u32::MAX);
        pass.sprite_scratch.extend_from_slice(bucket);
        let end = u32::try_from(pass.sprite_scratch.len()).unwrap_or(u32::MAX);
        *range = start..end;
    }
    upload_instance_buffer(
        "particle sprite instances",
        bytemuck::cast_slice(&pass.sprite_scratch),
        MAX_SPRITE_BUFFER_BYTES,
        &mut pass.sprite_buffer,
        &mut pass.sprite_capacity,
        &device,
        &queue,
    );

    pass.chip_count = u32::try_from(pass.chip_scratch.len()).unwrap_or(u32::MAX);
    upload_instance_buffer(
        "particle block chip instances",
        bytemuck::cast_slice(&pass.chip_scratch),
        MAX_CHIP_BUFFER_BYTES,
        &mut pass.chip_buffer,
        &mut pass.chip_capacity,
        &device,
        &queue,
    );
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::missed_set_if_neq,
        reason = "each cached bind group is rebuilt only when missing or texture view changes"
    )
)]
pub(crate) fn prepare_particle_bind_groups(
    pass: Option<ResMut<ParticlePass>>,
    extracted: Option<Res<ExtractedParticles>>,
    sprites: Option<Res<Sprites>>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
) {
    let (Some(mut pass), Some(extracted)) = (pass, extracted) else {
        return;
    };
    let pass = pass.as_mut();
    if pass.frame_bind_group.is_none() {
        let bind_group = device.create_bind_group(
            "particle frame",
            &cache.get_bind_group_layout(&pass.frame_layout),
            &ParticleFrameEntries {
                frame: &pass.frame_buffer,
            }
            .entries(),
        );
        pass.frame_bind_group = Some(bind_group);
    }

    let texture_layout = cache.get_bind_group_layout(&pass.texture_layout);
    for (slot, target) in pass
        .texture_bind_groups
        .iter_mut()
        .zip(extracted.texture_ids.iter())
    {
        let Some(target) = *target else {
            *slot = None;
            continue;
        };
        let Some(gpu) = images.get(target) else {
            *slot = None;
            continue;
        };
        if slot
            .as_ref()
            .is_some_and(|(id, view_id, _)| *id == target && *view_id == gpu.texture_view.id())
        {
            continue;
        }
        let bind_group = device.create_bind_group(
            "particle texture",
            &texture_layout,
            &ParticleTextureEntries {
                texture: &gpu.texture_view,
                sampler: &pass.nearest_sampler,
            }
            .entries(),
        );
        *slot = Some((target, gpu.texture_view.id(), bind_group));
    }

    if let Some(sprites) = sprites {
        let [a0, a1, a2, a3] = &sprites.atlases;
        let ids = [a0.view.id(), a1.view.id(), a2.view.id(), a3.view.id()];
        if !pass
            .atlas_bind_group
            .as_ref()
            .is_some_and(|(cached, _)| *cached == ids)
        {
            let bind_group = device.create_bind_group(
                "particle terrain atlases",
                &cache.get_bind_group_layout(&pass.atlas_layout),
                &TerrainAtlasEntries {
                    atlas0: &a0.view,
                    atlas1: &a1.view,
                    atlas2: &a2.view,
                    atlas3: &a3.view,
                    atlas_sampler: &sprites.atlas_sampler,
                }
                .entries(),
            );
            pass.atlas_bind_group = Some((ids, bind_group));
        }
    }
}

pub(crate) fn draw_particles(
    view: ViewQuery<&ViewDepthStencilTexture>,
    frame: Option<Res<DeferredFrame>>,
    pass: Option<Res<ParticlePass>>,
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (Some(frame), Some(pass)) = (frame, pass) else {
        return;
    };
    let Some(frame_group) = pass.frame_bind_group.as_ref() else {
        return;
    };
    let has_sprites = pass.sprite_buffer.is_some()
        && cache.get_render_pipeline(pass.sprite_pipeline).is_some()
        && pass
            .sprite_ranges
            .iter()
            .zip(pass.texture_bind_groups.iter())
            .any(|(range, bind)| !range.is_empty() && bind.is_some());
    let has_chips = pass.chip_count > 0
        && pass.chip_buffer.is_some()
        && pass.atlas_bind_group.is_some()
        && cache.get_render_pipeline(pass.chip_pipeline).is_some();
    if !has_sprites && !has_chips {
        return;
    }

    let depth = view.into_inner();
    let color_attachments = [Some(loaded(&frame.world))];
    let mut render = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("world particles"),
        color_attachments: &color_attachments,
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    render.set_bind_group(0, frame_group, &[]);

    if has_sprites
        && let (Some(pipeline), Some(buffer)) = (
            cache.get_render_pipeline(pass.sprite_pipeline),
            pass.sprite_buffer.as_ref(),
        )
    {
        render.set_render_pipeline(pipeline);
        render.set_vertex_buffer(0, buffer.slice(..));
        for (range, bind) in pass
            .sprite_ranges
            .iter()
            .zip(pass.texture_bind_groups.iter())
        {
            if let Some((_, _, texture_group)) = bind
                && !range.is_empty()
            {
                render.set_bind_group(1, texture_group, &[]);
                render.draw(0..6, range.clone());
            }
        }
    }

    if has_chips
        && let (Some(pipeline), Some(buffer), Some((_, atlas_group))) = (
            cache.get_render_pipeline(pass.chip_pipeline),
            pass.chip_buffer.as_ref(),
            pass.atlas_bind_group.as_ref(),
        )
    {
        render.set_render_pipeline(pipeline);
        render.set_bind_group(1, atlas_group, &[]);
        render.set_vertex_buffer(0, buffer.slice(..));
        render.draw(0..6, 0..pass.chip_count);
    }
}

#[cfg(test)]
mod tests {
    use naga::back::glsl;
    use naga::valid::{Capabilities, ValidationFlags, Validator};

    use crate::bindings::{ParticleFrameEntries, ParticleTextureEntries, TerrainAtlasEntries};

    const PARTICLES_WGSL: &str = include_str!("shaders/particles.wgsl");
    const BLOCK_CHIPS_WGSL: &str = include_str!("shaders/block_chips.wgsl");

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
        assert!(
            !module.entry_points.is_empty(),
            "{label} must define entry points"
        );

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
    fn particle_shaders_validate_for_webgpu_and_webgl2() {
        validate_shader(
            "particles",
            PARTICLES_WGSL,
            &[
                (0, ParticleFrameEntries::FRAME),
                (1, ParticleTextureEntries::TEXTURE),
                (1, ParticleTextureEntries::SAMPLER),
            ],
        );
        validate_shader(
            "block_chips",
            BLOCK_CHIPS_WGSL,
            &[
                (0, ParticleFrameEntries::FRAME),
                (1, TerrainAtlasEntries::ATLAS0),
                (1, TerrainAtlasEntries::ATLAS1),
                (1, TerrainAtlasEntries::ATLAS2),
                (1, TerrainAtlasEntries::ATLAS3),
                (1, TerrainAtlasEntries::ATLAS_SAMPLER),
            ],
        );
    }
}
