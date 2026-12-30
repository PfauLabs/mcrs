use std::ops::Range;

use bevy::asset::embedded_asset;
use bevy::color::{ColorToComponents, Srgba};
use bevy::core_pipeline::core_3d::CORE_3D_DEPTH_FORMAT;
use bevy::ecs::system::SystemParam;
use bevy::mesh::VertexBufferLayout;
use bevy::prelude::*;
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::render_phase::TrackedRenderPass;
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use wgpu::util::align_to;

use crate::block_outline_bindings::BlockOutlineViewEntries;
use crate::roomy_buffer::write_roomy;
use mcrs_minecraft_render_format::{DEPTH_COMPARE, WORLD_IMAGE_FORMAT};
use mcrs_minecraft_render_frame::{
    ImprovedTransparency, RenderFramePlugin, WorldFrameView, WorldFrameViewSystems, descriptor,
    uniform_buffer,
};
use mcrs_minecraft_render_layout::{
    OUTLINE_FRAME_SIZE, OUTLINE_STROKE_SIZE, OutlineFrame, OutlineStroke, RenderLayoutPlugin,
};
use mcrs_minecraft_render_terrain::WorldFog;
use mcrs_minecraft_voxel_shape::{Aabb, OutlineEdge, outline_edges};
use mcrs_voxel::BlockPos;

const SEGMENT_BYTES: u64 = size_of::<[[f32; 3]; 2]>() as u64;
const REFERENCE_VIEWPORT_WIDTH: f32 = 1920.0;
const VIEW_SCALE: f32 = 255.0 / 256.0;
const PERSPECTIVE_SCALE: f32 = 4095.0 / 4096.0;
const ORTHOGRAPHIC_Z_OFFSET: f32 = 1.0 / 512.0;

#[derive(Component, Clone, Debug, PartialEq)]
#[require(OutlineStyle, Visibility)]
pub struct Outline {
    pub origin: BlockPos,
    pub edges: Vec<OutlineEdge>,
    pub surface: OutlineSurface,
}

impl Outline {
    pub const EMPTY: Self = Self {
        origin: BlockPos::new(0, 0, 0),
        edges: Vec::new(),
        surface: OutlineSurface::Solid,
    };

    #[must_use]
    pub fn from_boxes(origin: BlockPos, boxes: &[Aabb], surface: OutlineSurface) -> Self {
        Self {
            origin,
            edges: outline_edges(boxes),
            surface,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutlineSurface {
    Solid,
    Translucent,
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct OutlineStyle {
    pub normal: Stroke,
    pub high_contrast_outer: Stroke,
    pub high_contrast_inner: Stroke,
}

impl Default for OutlineStyle {
    fn default() -> Self {
        Self {
            normal: Stroke {
                color: Srgba::new(0.0, 0.0, 0.0, 102.0 / 255.0),
                width: StrokeWidth::Scaled(2.5),
            },
            high_contrast_outer: Stroke {
                color: Srgba::BLACK,
                width: StrokeWidth::Pixels(7.0),
            },
            high_contrast_inner: Stroke {
                color: Srgba::new(87.0 / 255.0, 1.0, 225.0 / 255.0, 1.0),
                width: StrokeWidth::Scaled(2.5),
            },
        }
    }
}

impl OutlineStyle {
    const fn stroke(&self, kind: StrokeKind) -> Stroke {
        match kind {
            StrokeKind::Normal => self.normal,
            StrokeKind::HighContrastOuter => self.high_contrast_outer,
            StrokeKind::HighContrastInner => self.high_contrast_inner,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub color: Srgba,
    pub width: StrokeWidth,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StrokeWidth {
    Pixels(f32),
    Scaled(f32),
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, ExtractResource)]
#[extract_app(RenderApp)]
pub struct HighContrastBlockOutline(pub bool);

pub struct OutlineRenderPlugin;

impl Plugin for OutlineRenderPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<RenderFramePlugin>() {
            app.add_plugins(RenderFramePlugin);
        }
        if !app.is_plugin_added::<RenderLayoutPlugin>() {
            app.add_plugins(RenderLayoutPlugin);
        }
        embedded_asset!(app, "shaders/block_outline.wesl");
        app.init_resource::<HighContrastBlockOutline>()
            .add_plugins(ExtractResourcePlugin::<HighContrastBlockOutline>::default());
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_resource::<OutlineSegments>()
            .init_resource::<OutlineRecords>()
            .add_systems(RenderStartup, init_outlines)
            .add_systems(ExtractSchedule, extract_outlines.run_if(outlines_changed))
            .add_systems(
                Render,
                prepare_outlines
                    .in_set(RenderSystems::Prepare)
                    .after(WorldFrameViewSystems)
                    .run_if(resource_exists::<OutlinePass>)
                    .run_if(has_segments),
            );
    }
}

struct OutlineRecord {
    entity: Entity,
    origin: BlockPos,
    surface: OutlineSurface,
    style: OutlineStyle,
    segments: Range<u32>,
}

impl OutlineRecord {
    fn stroke(&self, kind: StrokeKind) -> OutlineStroke {
        let Stroke { color, width } = self.style.stroke(kind);
        let (min_width, width_per_viewport_pixel) = match width {
            StrokeWidth::Pixels(width) => (width, 0.0),
            StrokeWidth::Scaled(width) => (width, width / REFERENCE_VIEWPORT_WIDTH),
        };
        OutlineStroke {
            color: color.to_f32_array(),
            block: self.origin.to_array(),
            min_width,
            width_per_viewport_pixel,
            ..default()
        }
    }

    fn edge_bytes(&self) -> Range<u64> {
        u64::from(self.segments.start) * SEGMENT_BYTES..u64::from(self.segments.end) * SEGMENT_BYTES
    }
}

#[derive(Resource, Default)]
struct OutlineSegments(Vec<[[f32; 3]; 2]>);

#[derive(Resource, Default)]
struct OutlineRecords(Vec<OutlineRecord>);

type OutlineData = (
    Entity,
    Ref<'static, Outline>,
    Ref<'static, OutlineStyle>,
    Ref<'static, InheritedVisibility>,
);

type ChangedOutline = (
    With<Outline>,
    Or<(
        Changed<Outline>,
        Changed<OutlineStyle>,
        Changed<InheritedVisibility>,
    )>,
);

fn outlines_changed(
    changed: Extract<Query<(), ChangedOutline>>,
    outlines: Extract<Query<OutlineData>>,
    records: Res<OutlineRecords>,
) -> bool {
    outlines.iter().len() != records.0.len() || !changed.is_empty()
}

fn extract_outlines(
    outlines: Extract<Query<OutlineData>>,
    mut segments: ResMut<OutlineSegments>,
    mut records: ResMut<OutlineRecords>,
) {
    let is_same_geometry = outlines.iter().len() == records.0.len()
        && !outlines
            .iter()
            .any(|(_, outline, _, visibility)| outline.is_changed() || visibility.is_changed());
    if is_same_geometry {
        for record in &mut records.0 {
            if let Ok((_, _, style, _)) = outlines.get(record.entity) {
                record.style = *style;
            }
        }
        return;
    }
    segments.0.clear();
    records.0.clear();
    for (entity, outline, style, visibility) in &outlines {
        let start = segments.0.len() as u32;
        if visibility.get() {
            segments
                .0
                .extend(outline.edges.iter().map(|edge| [edge.start, edge.end]));
        }
        records.0.push(OutlineRecord {
            entity,
            origin: outline.origin,
            surface: outline.surface,
            style: *style,
            segments: start..segments.0.len() as u32,
        });
    }
}

fn has_segments(segments: Res<OutlineSegments>) -> bool {
    !segments.0.is_empty()
}

#[derive(Clone, Copy)]
enum StrokeKind {
    Normal,
    HighContrastOuter,
    HighContrastInner,
}

impl StrokeKind {
    const ALL: [Self; 3] = [
        Self::Normal,
        Self::HighContrastOuter,
        Self::HighContrastInner,
    ];
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum OutlineStage {
    HighContrast,
    Solid,
    Translucent,
}

impl OutlineStage {
    const fn strokes(self) -> &'static [StrokeKind] {
        match self {
            Self::HighContrast => &[StrokeKind::HighContrastOuter, StrokeKind::HighContrastInner],
            Self::Solid | Self::Translucent => &[StrokeKind::Normal],
        }
    }

    fn draws(self, surface: OutlineSurface) -> bool {
        match self {
            Self::HighContrast => true,
            Self::Solid => surface == OutlineSurface::Solid,
            Self::Translucent => surface == OutlineSurface::Translucent,
        }
    }
}

#[derive(Resource)]
struct OutlinePass {
    view_layout: BindGroupLayoutDescriptor,
    normal: CachedRenderPipelineId,
    normal_without_depth_write: CachedRenderPipelineId,
    high_contrast_outer: CachedRenderPipelineId,
    high_contrast_inner: CachedRenderPipelineId,
    frame: Buffer,
    edges: Option<Buffer>,
    strokes: Option<Buffer>,
    stroke_group: Option<BindGroup>,
    stroke_stride: u32,
    stroke_bytes: Vec<u8>,
}

impl OutlinePass {
    const fn pipeline(
        &self,
        kind: StrokeKind,
        transparency: ImprovedTransparency,
    ) -> CachedRenderPipelineId {
        match kind {
            StrokeKind::Normal if transparency.0 => self.normal_without_depth_write,
            StrokeKind::Normal => self.normal,
            StrokeKind::HighContrastOuter => self.high_contrast_outer,
            StrokeKind::HighContrastInner => self.high_contrast_inner,
        }
    }

    fn upload_edges(
        &mut self,
        segments: &OutlineSegments,
        device: &RenderDevice,
        queue: &RenderQueue,
    ) {
        let bytes: &[u8] = bytemuck::cast_slice(segments.0.as_slice());
        write_roomy(
            &mut self.edges,
            "block outline edges",
            BufferUsages::VERTEX,
            bytes,
            device,
            queue,
        );
    }

    fn upload_strokes(
        &mut self,
        records: &OutlineRecords,
        device: &RenderDevice,
        queue: &RenderQueue,
        cache: &PipelineCache,
    ) {
        self.stroke_bytes.clear();
        for record in &records.0 {
            for kind in StrokeKind::ALL {
                let end = self.stroke_bytes.len() + self.stroke_stride as usize;
                self.stroke_bytes
                    .extend_from_slice(bytemuck::bytes_of(&record.stroke(kind)));
                self.stroke_bytes.resize(end, 0);
            }
        }
        let is_reallocated = write_roomy(
            &mut self.strokes,
            "block outline strokes",
            BufferUsages::UNIFORM,
            &self.stroke_bytes,
            device,
            queue,
        );
        if is_reallocated && let Some(stroke) = &self.strokes {
            self.stroke_group = Some(
                device.create_bind_group(
                    "block outline",
                    &cache.get_bind_group_layout(&self.view_layout),
                    &BlockOutlineViewEntries {
                        frame: &self.frame,
                        stroke,
                    }
                    .entries(),
                ),
            );
        }
    }
}

#[derive(SystemParam)]
pub(crate) struct OutlineDraws<'w> {
    pass: Option<Res<'w, OutlinePass>>,
    records: Option<Res<'w, OutlineRecords>>,
    high_contrast: Option<Res<'w, HighContrastBlockOutline>>,
    improved_transparency: Option<Res<'w, ImprovedTransparency>>,
    cache: Res<'w, PipelineCache>,
}

impl OutlineDraws<'_> {
    pub(crate) fn draw<'pass>(
        &'pass self,
        stage: OutlineStage,
        render: &mut TrackedRenderPass<'pass>,
    ) {
        let is_high_contrast = self.high_contrast.as_deref().is_some_and(|flag| flag.0);
        if is_high_contrast != (stage == OutlineStage::HighContrast) {
            return;
        }
        let (Some(pass), Some(records)) = (self.pass.as_deref(), self.records.as_deref()) else {
            return;
        };
        let (Some(edges), Some(group)) = (&pass.edges, &pass.stroke_group) else {
            return;
        };
        let transparency = self
            .improved_transparency
            .as_deref()
            .copied()
            .unwrap_or_default();
        for &kind in stage.strokes() {
            let Some(pipeline) = self
                .cache
                .get_render_pipeline(pass.pipeline(kind, transparency))
            else {
                continue;
            };
            for (outline, record) in records.0.iter().enumerate() {
                if record.segments.is_empty() || !stage.draws(record.surface) {
                    continue;
                }
                let slot = outline * StrokeKind::ALL.len() + kind as usize;
                render.set_render_pipeline(pipeline);
                render.set_bind_group(0, group, &[slot as u32 * pass.stroke_stride]);
                render.set_vertex_buffer(0, edges.slice(record.edge_bytes()));
                render.draw(0..6, 0..record.segments.len() as u32);
            }
        }
    }
}

fn init_outlines(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
) {
    let view_layout = BlockOutlineViewEntries::layout();
    let shader = asset_server.load("embedded://mcrs_minecraft_render/shaders/block_outline.wesl");
    let queue = |label: &str, blend, depth_stencil| {
        let descriptor = descriptor(
            label.to_owned(),
            vec![view_layout.clone()],
            &shader,
            "vertex".into(),
            "fragment".into(),
            WORLD_IMAGE_FORMAT,
            blend,
        );
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            vertex: VertexState {
                buffers: vec![VertexBufferLayout::from_vertex_formats(
                    VertexStepMode::Instance,
                    [VertexFormat::Float32x3, VertexFormat::Float32x3],
                )],
                ..descriptor.vertex
            },
            primitive: PrimitiveState {
                topology: PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..default()
            },
            depth_stencil: Some(depth_stencil),
            ..descriptor
        })
    };
    let depth_write = DepthStencilState {
        format: CORE_3D_DEPTH_FORMAT,
        depth_write_enabled: Some(true),
        depth_compare: Some(DEPTH_COMPARE),
        stencil: default(),
        bias: default(),
    };
    let normal = queue(
        "block outline",
        Some(BlendState::ALPHA_BLENDING),
        depth_write.clone(),
    );
    let normal_without_depth_write = queue(
        "block outline without depth write",
        Some(BlendState::ALPHA_BLENDING),
        DepthStencilState {
            depth_write_enabled: Some(false),
            ..depth_write.clone()
        },
    );
    let high_contrast_outer = queue(
        "high contrast block outline outer",
        None,
        depth_write.clone(),
    );
    let high_contrast_inner = queue(
        "high contrast block outline inner",
        None,
        DepthStencilState {
            bias: DepthBiasState {
                constant: 1,
                slope_scale: 1.0,
                clamp: 0.0,
            },
            ..depth_write
        },
    );
    commands.insert_resource(OutlinePass {
        view_layout,
        normal,
        normal_without_depth_write,
        high_contrast_outer,
        high_contrast_inner,
        frame: uniform_buffer("block outline frame", OUTLINE_FRAME_SIZE, &device),
        edges: None,
        strokes: None,
        stroke_group: None,
        stroke_stride: align_to(
            OUTLINE_STROKE_SIZE as u32,
            device.limits().min_uniform_buffer_offset_alignment,
        ),
        stroke_bytes: Vec::new(),
    });
}

fn prepare_outlines(
    mut pass: ResMut<OutlinePass>,
    segments: Res<OutlineSegments>,
    records: Res<OutlineRecords>,
    frame_view: Option<Res<WorldFrameView>>,
    fog: Option<Res<WorldFog>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    cache: Res<PipelineCache>,
) {
    if segments.is_changed() || pass.edges.is_none() {
        pass.upload_edges(&segments, &device, &queue);
    }
    if records.is_changed() || pass.strokes.is_none() {
        pass.upload_strokes(&records, &device, &queue, &cache);
    }
    let Some(WorldFrameView(view)) = frame_view.as_deref() else {
        return;
    };
    let fog = fog.as_deref().copied().unwrap_or_default();
    let is_orthographic = view.clip_from_view.w_axis.w == 1.0;
    let (view_scale, view_z_offset) = if is_orthographic {
        (VIEW_SCALE, ORTHOGRAPHIC_Z_OFFSET)
    } else {
        (PERSPECTIVE_SCALE * VIEW_SCALE, 0.0)
    };
    let frame = OutlineFrame {
        view_from_relative: view.view_from_relative.to_cols_array(),
        clip_from_view: view.clip_from_view.to_cols_array(),
        fog_color: [fog.color[0], fog.color[1], fog.color[2], 1.0],
        viewport: view.viewport.to_array(),
        fog_environmental: fog.environmental.to_array(),
        fog_render_distance: fog.render_distance.to_array(),
        camera_offset: view.camera_offset.to_array(),
        view_scale,
        section: view.camera_section.to_array(),
        view_z_offset,
        ..default()
    };
    queue.write_buffer(&pass.frame, 0, bytemuck::bytes_of(&frame));
}
