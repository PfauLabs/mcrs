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
pub struct TextVertex {
    pub block: [i32; 3],
    pub offset: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 3],
    pub light: [f32; 2],
}

#[derive(Resource, Clone, Default, ExtractResource)]
#[extract_app(RenderApp)]
pub struct WorldText {
    pub vertices: Vec<TextVertex>,
    pub texture: Option<Handle<Image>>,
    pub revision: u64,
}

pub struct WorldTextPlugin;

impl Plugin for WorldTextPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/world_text.wesl");
        app.init_resource::<WorldText>()
            .add_plugins(ExtractResourcePlugin::<WorldText>::default());
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .add_systems(RenderStartup, init_text)
            .add_systems(
                Render,
                (
                    prepare_text
                        .in_set(RenderSystems::Prepare)
                        .after(WorldFrameViewSystems)
                        .run_if(resource_exists::<TextPass>)
                        .run_if(resource_exists::<WorldText>),
                    prepare_text_bind_groups
                        .in_set(RenderSystems::PrepareBindGroups)
                        .run_if(resource_exists::<TextPass>)
                        .run_if(resource_exists::<WorldText>),
                ),
            );
    }
}

#[derive(Resource)]
struct TextPass {
    view_layout: BindGroupLayoutDescriptor,
    texture_layout: BindGroupLayoutDescriptor,
    pipeline: CachedRenderPipelineId,
    buffer: Option<Buffer>,
    revision: Option<u64>,
    count: u32,
    view_buffer: Buffer,
    view: Option<BindGroup>,
    texture: Option<(AssetId<Image>, TextureViewId, BindGroup)>,
}

fn init_text(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
) {
    let view_layout = WorldTextViewEntries::layout();
    let texture_layout = WorldTextTexturesEntries::layout();
    let shader = asset_server.load("embedded://mcrs_minecraft_render/shaders/world_text.wesl");
    let pipeline = queue_pipeline(&view_layout, &texture_layout, &shader, &cache);
    commands.insert_resource(TextPass {
        view_layout,
        texture_layout,
        view_buffer: uniform_buffer("world text view", TEXT_FRAME_SIZE, &device),
        pipeline,
        buffer: None,
        revision: None,
        count: 0,
        view: None,
        texture: None,
    });
}

fn queue_pipeline(
    view_layout: &BindGroupLayoutDescriptor,
    texture_layout: &BindGroupLayoutDescriptor,
    shader: &Handle<Shader>,
    cache: &PipelineCache,
) -> CachedRenderPipelineId {
    let layout = vec![view_layout.clone(), texture_layout.clone()];
    let descriptor = descriptor(
        "world text".into(),
        layout,
        shader,
        "vertex".into(),
        "fragment".into(),
        WORLD_IMAGE_FORMAT,
        None,
    );
    cache.queue_render_pipeline(RenderPipelineDescriptor {
        vertex: VertexState {
            buffers: vec![VertexBufferLayout::from_vertex_formats(
                VertexStepMode::Vertex,
                [
                    VertexFormat::Sint32x3,
                    VertexFormat::Float32x3,
                    VertexFormat::Float32x2,
                    VertexFormat::Float32x3,
                    VertexFormat::Float32x2,
                ],
            )],
            ..descriptor.vertex
        },
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            cull_mode: Some(Face::Back),
            ..default()
        },
        depth_stencil: Some(DepthStencilState {
            format: CORE_3D_DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(DEPTH_COMPARE),
            stencil: default(),
            bias: default(),
        }),
        ..descriptor
    })
}

fn prepare_text(
    pass: Option<ResMut<TextPass>>,
    text: Option<Res<WorldText>>,
    frame_view: Option<Res<WorldFrameView>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let (Some(mut pass), Some(text)) = (pass, text) else {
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
    if pass.revision == Some(text.revision) {
        return;
    }
    pass.revision = Some(text.revision);
    pass.count = text.vertices.len() as u32;
    let bytes: &[u8] = bytemuck::cast_slice(text.vertices.as_slice());
    if bytes.is_empty() {
        return;
    }
    write_roomy(
        &mut pass.buffer,
        "world text vertices",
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
fn prepare_text_bind_groups(
    pass: Option<ResMut<TextPass>>,
    text: Option<Res<WorldText>>,
    images: Res<RenderAssets<GpuImage>>,
    lightmap: Option<Res<Lightmap>>,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
) {
    let (Some(mut pass), Some(text)) = (pass, text) else {
        return;
    };
    if pass.view.is_none() {
        let bind_group = device.create_bind_group(
            "world text view",
            &cache.get_bind_group_layout(&pass.view_layout),
            &WorldTextViewEntries {
                frame: &pass.view_buffer,
            }
            .entries(),
        );
        pass.view = Some(bind_group);
    }
    let (Some(texture), Some(lightmap)) = (&text.texture, lightmap) else {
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
        "world text texture",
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
pub(crate) struct WorldTextDraws<'w> {
    pass: Option<Res<'w, TextPass>>,
    cache: Res<'w, PipelineCache>,
}

impl WorldTextDraws<'_> {
    pub(crate) fn draw<'pass>(&'pass self, render: &mut TrackedRenderPass<'pass>) {
        let Some(pass) = self.pass.as_deref().filter(|pass| pass.count > 0) else {
            return;
        };
        let (Some(pipeline), Some(buffer), Some(view), Some((_, _, texture))) = (
            self.cache.get_render_pipeline(pass.pipeline),
            &pass.buffer,
            &pass.view,
            &pass.texture,
        ) else {
            return;
        };
        render.set_render_pipeline(pipeline);
        render.set_bind_group(0, view, &[]);
        render.set_bind_group(1, texture, &[]);
        render.set_vertex_buffer(0, buffer.slice(..));
        render.draw(0..pass.count, 0..1);
    }
}
