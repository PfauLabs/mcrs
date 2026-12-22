use std::num::NonZeroU64;

use bevy::asset::embedded_asset;
use bevy::core_pipeline::core_3d::CORE_3D_DEPTH_FORMAT;
use bevy::core_pipeline::schedule::Core3d;
use bevy::mesh::VertexBufferLayout;
use bevy::prelude::*;
use bevy::render::render_resource::binding_types::{
    sampler, texture_2d_array, uniform_buffer_sized,
};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::view::ViewDepthStencilTexture;
use bevy::render::{ExtractSchedule, MainWorld, Render, RenderApp, RenderStartup, RenderSystems};
use bevy::shader::Shader;
use mcrs_minecraft_mesh_format::face_shade;
use mcrs_minecraft_render_deferred::{ColorLoad, DeferredFrame};
use mcrs_minecraft_render_format::{DEPTH_COMPARE, GBUFFER_FORMATS};
use mcrs_minecraft_render_frame::{
    PassSlot, PassTimestamps, RenderPath, TerrainShade, WorldFrameView, WorldFrameViewSystems,
    WorldPass, uniform_buffer,
};
use mcrs_minecraft_render_sprites::{Sprites, SpritesSystems, Words, world_shader_defs};

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct WorldItemMeshVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub sprite_tint: u32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct WorldItemInstance {
    pub block: [i32; 3],
    pub offset: [f32; 3],
    pub spin: [f32; 2],
    pub light: [f32; 2],
    pub tints: [u32; 4],
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct WorldItemBatch {
    pub first_vertex: u32,
    pub vertex_count: u32,
    pub first_instance: u32,
    pub instance_count: u32,
}

#[derive(Resource, Default)]
pub struct WorldItems {
    pub mesh_vertices: Vec<WorldItemMeshVertex>,
    pub mesh_revision: u64,
    pub instances: Vec<WorldItemInstance>,
    pub batches: Vec<WorldItemBatch>,
    pub instance_revision: u64,
}

impl WorldItems {
    pub fn clear(&mut self) {
        if !self.instances.is_empty() || !self.batches.is_empty() {
            self.instances.clear();
            self.batches.clear();
            self.instance_revision = self.instance_revision.wrapping_add(1);
        }
    }

    pub fn replace_meshes(&mut self, vertices: &[WorldItemMeshVertex]) {
        if self.mesh_vertices != vertices {
            self.mesh_vertices.clear();
            self.mesh_vertices.extend_from_slice(vertices);
            self.mesh_revision = self.mesh_revision.wrapping_add(1);
        }
    }

    pub fn replace_instances(
        &mut self,
        instances: &[WorldItemInstance],
        batches: &[WorldItemBatch],
    ) {
        if self.instances != instances || self.batches != batches {
            self.instances.clear();
            self.instances.extend_from_slice(instances);
            self.batches.clear();
            self.batches.extend_from_slice(batches);
            self.instance_revision = self.instance_revision.wrapping_add(1);
        }
    }
}

#[derive(Resource, Default)]
struct ExtractedWorldItems {
    mesh_vertices: Vec<WorldItemMeshVertex>,
    mesh_revision: u64,
    instances: Vec<WorldItemInstance>,
    batches: Vec<WorldItemBatch>,
    instance_revision: u64,
}

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct WorldItemsFrame {
    clip_from_relative: [f32; 16],
    section: [i32; 3],
    shade_table: u32,
    camera_offset: [f32; 3],
    _pad: u32,
}

const FRAME_BYTES: u64 = size_of::<WorldItemsFrame>() as u64;
const MESH_VERTEX_BYTES: u64 = size_of::<WorldItemMeshVertex>() as u64;
const INSTANCE_BYTES: u64 = size_of::<WorldItemInstance>() as u64;

const _: () = {
    assert!(MESH_VERTEX_BYTES == 36);
    assert!(INSTANCE_BYTES == 56);
};

pub(crate) struct WorldItemsPlugin;

impl Plugin for WorldItemsPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/world_items.wesl");
        app.init_resource::<WorldItems>();
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_resource::<ExtractedWorldItems>()
            .add_systems(
                ExtractSchedule,
                extract_world_items.run_if(world_items_extract_due),
            )
            .add_systems(RenderStartup, init_world_items)
            .add_systems(
                Render,
                (
                    prepare_world_items
                        .in_set(RenderSystems::Prepare)
                        .after(WorldFrameViewSystems)
                        .after(SpritesSystems)
                        .run_if(resource_exists::<WorldItemsPass>),
                    prepare_world_items_bind_group
                        .in_set(RenderSystems::PrepareBindGroups)
                        .after(SpritesSystems)
                        .run_if(resource_exists::<WorldItemsPass>)
                        .run_if(resource_exists::<Sprites>),
                ),
            )
            .add_systems(
                Core3d,
                draw_world_items
                    .in_set(WorldPass::Entities)
                    .run_if(resource_exists::<WorldItemsPass>),
            );
    }
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
fn world_items_extract_due(main: Res<MainWorld>, extracted: Res<ExtractedWorldItems>) -> bool {
    main.get_resource::<WorldItems>().is_some_and(|items| {
        items.mesh_revision != extracted.mesh_revision
            || items.instance_revision != extracted.instance_revision
    })
}

fn extract_world_items(main: Res<MainWorld>, mut extracted: ResMut<ExtractedWorldItems>) {
    let Some(items) = main.get_resource::<WorldItems>() else {
        return;
    };
    if extracted.mesh_revision != items.mesh_revision {
        extracted.mesh_vertices.clear();
        extracted
            .mesh_vertices
            .extend_from_slice(&items.mesh_vertices);
        extracted.mesh_revision = items.mesh_revision;
    }
    if extracted.instance_revision != items.instance_revision {
        extracted.instances.clear();
        extracted.instances.extend_from_slice(&items.instances);
        extracted.batches.clear();
        extracted.batches.extend_from_slice(&items.batches);
        extracted.instance_revision = items.instance_revision;
    }
}

#[derive(Resource)]
struct WorldItemsPass {
    layout: BindGroupLayoutDescriptor,
    pipeline: CachedRenderPipelineId,
    frame_buffer: Buffer,
    mesh_buffer: Option<Buffer>,
    mesh_capacity: u64,
    mesh_count: u32,
    mesh_revision: Option<u64>,
    instance_buffer: Option<Buffer>,
    instance_capacity: u64,
    instance_count: u32,
    instance_revision: Option<u64>,
    batches: Vec<WorldItemBatch>,
    atlas_key: Option<[TextureId; 4]>,
    bind_group: Option<BindGroup>,
}

fn mesh_vertex_buffer_layout() -> VertexBufferLayout {
    VertexBufferLayout {
        array_stride: MESH_VERTEX_BYTES,
        step_mode: VertexStepMode::Vertex,
        attributes: vec![
            VertexAttribute {
                format: VertexFormat::Float32x3,
                offset: 0,
                shader_location: 0,
            },
            VertexAttribute {
                format: VertexFormat::Float32x3,
                offset: 12,
                shader_location: 1,
            },
            VertexAttribute {
                format: VertexFormat::Float32x2,
                offset: 24,
                shader_location: 2,
            },
            VertexAttribute {
                format: VertexFormat::Uint32,
                offset: 32,
                shader_location: 3,
            },
        ],
    }
}

fn instance_buffer_layout() -> VertexBufferLayout {
    VertexBufferLayout {
        array_stride: INSTANCE_BYTES,
        step_mode: VertexStepMode::Instance,
        attributes: vec![
            VertexAttribute {
                format: VertexFormat::Sint32x3,
                offset: 0,
                shader_location: 4,
            },
            VertexAttribute {
                format: VertexFormat::Float32x3,
                offset: 12,
                shader_location: 5,
            },
            VertexAttribute {
                format: VertexFormat::Float32x2,
                offset: 24,
                shader_location: 6,
            },
            VertexAttribute {
                format: VertexFormat::Float32x2,
                offset: 32,
                shader_location: 7,
            },
            VertexAttribute {
                format: VertexFormat::Uint32x4,
                offset: 40,
                shader_location: 8,
            },
        ],
    }
}

fn init_world_items(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
    path: Res<RenderPath>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "world items",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::VERTEX_FRAGMENT,
            (
                uniform_buffer_sized(false, NonZeroU64::new(FRAME_BYTES)),
                texture_2d_array(TextureSampleType::Float { filterable: true }),
                texture_2d_array(TextureSampleType::Float { filterable: true }),
                texture_2d_array(TextureSampleType::Float { filterable: true }),
                texture_2d_array(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
                Words::layout(*path),
                Words::layout(*path),
            ),
        ),
    );
    let shader: Handle<Shader> =
        asset_server.load("embedded://mcrs_minecraft_render/shaders/world_items.wesl");
    let defs = world_shader_defs(*path);
    let targets = GBUFFER_FORMATS
        .map(|format| {
            Some(ColorTargetState {
                format,
                blend: None,
                write_mask: ColorWrites::ALL,
            })
        })
        .into();
    let pipeline = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("world items".into()),
        layout: vec![layout.clone()],
        vertex: VertexState {
            shader: shader.clone(),
            shader_defs: defs.clone(),
            entry_point: Some("vertex".into()),
            buffers: vec![mesh_vertex_buffer_layout(), instance_buffer_layout()],
            ..default()
        },
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..default()
        },
        depth_stencil: Some(DepthStencilState {
            format: CORE_3D_DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(DEPTH_COMPARE),
            stencil: default(),
            bias: default(),
        }),
        multisample: MultisampleState::default(),
        fragment: Some(FragmentState {
            shader,
            shader_defs: defs,
            entry_point: Some("fragment".into()),
            targets,
            ..default()
        }),
        ..default()
    });
    commands.insert_resource(WorldItemsPass {
        layout,
        pipeline,
        frame_buffer: uniform_buffer("world items frame", FRAME_BYTES, &device),
        mesh_buffer: None,
        mesh_capacity: 0,
        mesh_count: 0,
        mesh_revision: None,
        instance_buffer: None,
        instance_capacity: 0,
        instance_count: 0,
        instance_revision: None,
        batches: Vec::new(),
        atlas_key: None,
        bind_group: None,
    });
}

fn upload_vertex_buffer(
    buffer: &mut Option<Buffer>,
    capacity: &mut u64,
    label: &'static str,
    bytes: &[u8],
    device: &RenderDevice,
    queue: &RenderQueue,
) {
    if bytes.is_empty() {
        return;
    }
    let size = bytes.len() as u64;
    if buffer.is_none() || *capacity < size {
        let next = (size * 2).next_power_of_two();
        *buffer = Some(device.create_buffer(&BufferDescriptor {
            label: Some(label),
            size: next,
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
        *capacity = next;
    }
    if let Some(buf) = buffer.as_ref() {
        queue.write_buffer(buf, 0, bytes);
    }
}

fn prepare_world_items(
    mut pass: ResMut<WorldItemsPass>,
    extracted: Res<ExtractedWorldItems>,
    frame_view: Option<Res<WorldFrameView>>,
    shade: Option<Res<TerrainShade>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let pass = &mut *pass;
    if pass.mesh_revision != Some(extracted.mesh_revision) {
        pass.mesh_revision = Some(extracted.mesh_revision);
        pass.mesh_count = u32::try_from(extracted.mesh_vertices.len()).unwrap_or(0);
        if pass.mesh_count > 0 {
            upload_vertex_buffer(
                &mut pass.mesh_buffer,
                &mut pass.mesh_capacity,
                "world items meshes",
                bytemuck::cast_slice(extracted.mesh_vertices.as_slice()),
                &device,
                &queue,
            );
        }
    }
    if pass.instance_revision != Some(extracted.instance_revision) {
        pass.instance_revision = Some(extracted.instance_revision);
        pass.instance_count = u32::try_from(extracted.instances.len()).unwrap_or(0);
        pass.batches.clear();
        pass.batches.extend_from_slice(&extracted.batches);
        if pass.instance_count > 0 {
            upload_vertex_buffer(
                &mut pass.instance_buffer,
                &mut pass.instance_capacity,
                "world items instances",
                bytemuck::cast_slice(extracted.instances.as_slice()),
                &device,
                &queue,
            );
        }
    }
    if !pass.batches.is_empty()
        && let Some(WorldFrameView(view)) = frame_view.as_deref()
    {
        let shade_table = shade.map_or(0, |shade| face_shade::shader_index(shade.0));
        queue.write_buffer(
            &pass.frame_buffer,
            0,
            bytemuck::bytes_of(&WorldItemsFrame {
                clip_from_relative: view.clip_from_relative.to_cols_array(),
                section: view.camera_section.to_array(),
                shade_table,
                camera_offset: view.camera_offset.to_array(),
                _pad: 0,
            }),
        );
    }
}

fn prepare_world_items_bind_group(
    mut pass: ResMut<WorldItemsPass>,
    sprites: Res<Sprites>,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
) {
    let key = sprites.atlases.each_ref().map(|slot| slot.texture.id());
    if pass.atlas_key == Some(key) && pass.bind_group.is_some() {
        return;
    }
    let bind_group = device.create_bind_group(
        "world items",
        &cache.get_bind_group_layout(&pass.layout),
        &BindGroupEntries::sequential((
            pass.frame_buffer.as_entire_binding(),
            &sprites.atlases[0].view,
            &sprites.atlases[1].view,
            &sprites.atlases[2].view,
            &sprites.atlases[3].view,
            &sprites.atlas_sampler,
            sprites.frames.binding(),
            sprites.table.binding(),
        )),
    );
    pass.atlas_key = Some(key);
    pass.bind_group = Some(bind_group);
}

fn draw_world_items(
    depth: ViewQuery<&ViewDepthStencilTexture>,
    frame: Option<Res<DeferredFrame>>,
    pass: Res<WorldItemsPass>,
    cache: Res<PipelineCache>,
    timestamps: Res<PassTimestamps>,
    mut ctx: RenderContext,
) {
    if pass.batches.is_empty() || pass.mesh_count == 0 || pass.instance_count == 0 {
        return;
    }
    let (Some(frame), Some(mesh_buffer), Some(instance_buffer), Some(bind_group), Some(pipeline)) = (
        frame.as_deref(),
        pass.mesh_buffer.as_ref(),
        pass.instance_buffer.as_ref(),
        pass.bind_group.as_ref(),
        cache.get_render_pipeline(pass.pipeline),
    ) else {
        return;
    };
    let depth = depth.into_inner();
    let mut render = frame.gbuffer_pass(
        &mut ctx,
        "world items",
        depth,
        ColorLoad::Keep,
        timestamps.render(PassSlot::WorldItems),
    );
    render.set_render_pipeline(pipeline);
    render.set_bind_group(0, bind_group, &[]);
    render.set_vertex_buffer(0, mesh_buffer.slice(..));
    for batch in &pass.batches {
        let (Some(v_end), Some(i_end)) = (
            batch.first_vertex.checked_add(batch.vertex_count),
            batch.first_instance.checked_add(batch.instance_count),
        ) else {
            continue;
        };
        if batch.vertex_count == 0
            || batch.instance_count == 0
            || v_end > pass.mesh_count
            || i_end > pass.instance_count
        {
            continue;
        }
        let start = u64::from(batch.first_instance) * INSTANCE_BYTES;
        let end = start + u64::from(batch.instance_count) * INSTANCE_BYTES;
        render.set_vertex_buffer(1, instance_buffer.slice(start..end));
        render.draw(batch.first_vertex..v_end, 0..batch.instance_count);
    }
}
