use bevy::asset::embedded_asset;
use bevy::core_pipeline::core_3d::CORE_3D_DEPTH_FORMAT;
use bevy::ecs::system::SystemParam;
use bevy::mesh::VertexBufferLayout;
use bevy::prelude::*;
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_phase::TrackedRenderPass;
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::texture::GpuImage;
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};
use bevy::shader::Shader;

use crate::roomy_buffer::write_roomy;
use crate::world_text_bindings::{WorldTextTexturesEntries, WorldTextViewEntries};
use mcrs_minecraft_render_deferred::Lightmap;
use mcrs_minecraft_render_format::{DEPTH_COMPARE, WORLD_IMAGE_FORMAT};
use mcrs_minecraft_render_frame::{
    WorldFrameView, WorldFrameViewSystems, descriptor, uniform_buffer,
};
use mcrs_minecraft_render_layout::{TEXT_FRAME_SIZE, TextFrame};

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct NameTagVertex {
    pub block: [i32; 3],
    pub offset: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    pub light: [f32; 2],
}

pub const SOLID_UV: [f32; 2] = [-1.0, -1.0];

#[derive(Resource, Clone, Default, ExtractResource)]
#[extract_app(RenderApp)]
pub struct NameTags {
    pub vertices: Vec<NameTagVertex>,
    pub through: u32,
    pub texture: Option<Handle<Image>>,
    pub revision: u64,
}

pub struct NameTagRenderPlugin;

impl Plugin for NameTagRenderPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/name_tag.wesl");
        app.init_resource::<NameTags>()
            .add_plugins(ExtractResourcePlugin::<NameTags>::default());
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .add_systems(RenderStartup, init_pass)
            .add_systems(
                Render,
                (
                    prepare
                        .in_set(RenderSystems::Prepare)
                        .after(WorldFrameViewSystems)
                        .run_if(resource_exists::<NameTagPass>)
                        .run_if(resource_exists::<NameTags>),
                    prepare_bind_groups
                        .in_set(RenderSystems::PrepareBindGroups)
                        .run_if(resource_exists::<NameTagPass>)
                        .run_if(resource_exists::<NameTags>),
                ),
            );
    }
}

#[derive(Resource)]
struct NameTagPass {
    view_layout: BindGroupLayoutDescriptor,
    texture_layout: BindGroupLayoutDescriptor,
    pipelines: [CachedRenderPipelineId; 2],
    buffer: Option<Buffer>,
    revision: Option<u64>,
    count: u32,
    through: u32,
    view_buffer: Buffer,
    view: Option<BindGroup>,
    texture: Option<(AssetId<Image>, TextureViewId, BindGroup)>,
}

fn init_pass(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
) {
    let view_layout = WorldTextViewEntries::layout();
    let texture_layout = WorldTextTexturesEntries::layout();
    let shader = asset_server.load("embedded://mcrs_minecraft_render/shaders/name_tag.wesl");
    let pipelines = [
        queue_pipeline(
            &view_layout,
            &texture_layout,
            &shader,
            &cache,
            "name tag through",
            CompareFunction::Always,
        ),
        queue_pipeline(
            &view_layout,
            &texture_layout,
            &shader,
            &cache,
            "name tag",
            DEPTH_COMPARE,
        ),
    ];
    commands.insert_resource(NameTagPass {
        view_layout,
        texture_layout,
        view_buffer: uniform_buffer("name tag view", TEXT_FRAME_SIZE, &device),
        pipelines,
        buffer: None,
        revision: None,
        count: 0,
        through: 0,
        view: None,
        texture: None,
    });
}

fn queue_pipeline(
    view_layout: &BindGroupLayoutDescriptor,
    texture_layout: &BindGroupLayoutDescriptor,
    shader: &Handle<Shader>,
    cache: &PipelineCache,
    label: &str,
    depth_compare: CompareFunction,
) -> CachedRenderPipelineId {
    let layout = vec![view_layout.clone(), texture_layout.clone()];
    let descriptor = descriptor(
        label.into(),
        layout,
        shader,
        "vertex".into(),
        "fragment".into(),
        WORLD_IMAGE_FORMAT,
        Some(BlendState::ALPHA_BLENDING),
    );
    cache.queue_render_pipeline(RenderPipelineDescriptor {
        vertex: VertexState {
            buffers: vec![VertexBufferLayout::from_vertex_formats(
                VertexStepMode::Vertex,
                [
                    VertexFormat::Sint32x3,
                    VertexFormat::Float32x3,
                    VertexFormat::Float32x2,
                    VertexFormat::Float32x4,
                    VertexFormat::Float32x2,
                ],
            )],
            ..descriptor.vertex
        },
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..default()
        },
        depth_stencil: Some(DepthStencilState {
            format: CORE_3D_DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(depth_compare),
            stencil: default(),
            bias: default(),
        }),
        ..descriptor
    })
}

fn prepare(
    pass: Option<ResMut<NameTagPass>>,
    tags: Option<Res<NameTags>>,
    frame_view: Option<Res<WorldFrameView>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let (Some(mut pass), Some(tags)) = (pass, tags) else {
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
    if pass.revision == Some(tags.revision) {
        return;
    }
    pass.revision = Some(tags.revision);
    pass.count = tags.vertices.len() as u32;
    pass.through = tags.through.min(pass.count);
    let bytes: &[u8] = bytemuck::cast_slice(tags.vertices.as_slice());
    if bytes.is_empty() {
        return;
    }
    write_roomy(
        &mut pass.buffer,
        "name tag vertices",
        BufferUsages::VERTEX,
        bytes,
        &device,
        &queue,
    );
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::missed_set_if_neq,
        reason = "the system writes a cached bind group only after it finds the entry missing or stale, so each write is a change"
    )
)]
fn prepare_bind_groups(
    pass: Option<ResMut<NameTagPass>>,
    tags: Option<Res<NameTags>>,
    images: Res<RenderAssets<GpuImage>>,
    lightmap: Option<Res<Lightmap>>,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
) {
    let (Some(mut pass), Some(tags)) = (pass, tags) else {
        return;
    };
    if pass.view.is_none() {
        let bind_group = device.create_bind_group(
            "name tag view",
            &cache.get_bind_group_layout(&pass.view_layout),
            &WorldTextViewEntries {
                frame: &pass.view_buffer,
            }
            .entries(),
        );
        pass.view = Some(bind_group);
    }
    let (Some(texture), Some(lightmap)) = (&tags.texture, lightmap) else {
        return;
    };
    if pass
        .texture
        .as_ref()
        .is_some_and(|(id, view, _)| *id == texture.id() && *view == lightmap.view.id())
    {
        return;
    }
    let Some(gpu) = images.get(texture.id()) else {
        pass.texture = None;
        return;
    };
    let bind_group = device.create_bind_group(
        "name tag texture",
        &cache.get_bind_group_layout(&pass.texture_layout),
        &WorldTextTexturesEntries {
            font_page: &gpu.texture_view,
            font_sampler: &gpu.sampler,
            lightmap_levels: &lightmap.view,
            lightmap_sampler: &lightmap.sampler,
        }
        .entries(),
    );
    pass.texture = Some((texture.id(), lightmap.view.id(), bind_group));
}

#[derive(SystemParam)]
pub(crate) struct NameTagDraws<'w> {
    pass: Option<Res<'w, NameTagPass>>,
    cache: Res<'w, PipelineCache>,
}

impl NameTagDraws<'_> {
    pub(crate) fn draw<'pass>(&'pass self, render: &mut TrackedRenderPass<'pass>) {
        let Some(pass) = self.pass.as_deref().filter(|pass| pass.count > 0) else {
            return;
        };
        let [through, world] = pass.pipelines;
        let (Some(through), Some(world), Some(buffer), Some(view), Some((_, _, texture))) = (
            self.cache.get_render_pipeline(through),
            self.cache.get_render_pipeline(world),
            &pass.buffer,
            &pass.view,
            &pass.texture,
        ) else {
            return;
        };
        render.set_bind_group(0, view, &[]);
        render.set_bind_group(1, texture, &[]);
        render.set_vertex_buffer(0, buffer.slice(..));
        render.set_render_pipeline(through);
        render.draw(0..pass.through, 0..1);
        render.set_render_pipeline(world);
        render.draw(pass.through..pass.count, 0..1);
    }
}
