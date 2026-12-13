use std::sync::Arc;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::camera::ExtractedCamera;
use bevy::render::extract_resource::ExtractResource;
use bevy::render::render_phase::TrackedRenderPass;
use bevy::render::render_resource::{
    BindGroup, BindGroupLayoutDescriptor, Buffer, PipelineCache, RenderPipeline,
};
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::view::{ExtractedView, ViewDepthStencilTexture, ViewTarget, ViewUniformOffset};
use mcrs_minecraft_fog::FogRamp;
use mcrs_minecraft_mesh_format::face_shade;
use mcrs_minecraft_mesh_format::pack::{GROUP_QUADS, SECTION_SIZE};
use mcrs_minecraft_mesh_format::{DrawKind, Group};

use crate::arenas::Arenas;
use crate::binds::Frame;
use crate::binds::{Bindings, DrawInputs};
use crate::budget::{Budget, TerrainBudget};
use crate::cull::{Cull, CullInputs};
use crate::draw_mask::DrawMask;
use crate::draws::{DrawList, PARAMS_STRIDE};
use crate::layer::LayerGroup;
use crate::stats::{FrameCounts, VERTICES_PER_QUAD};
use crate::terrain_bindings::{TerrainDrawEntries, TerrainViewEntries};
use mcrs_minecraft_render_deferred::{Hiz, Lightmap, PyramidLevels};
use mcrs_minecraft_render_frame::{PassTimestamps, RenderPath, TerrainShade, WorldFrameView};
use mcrs_minecraft_render_layout::{CameraUniform, DrawArgRow};
use mcrs_minecraft_render_sprites::Sprites;

#[derive(Resource, Clone, Copy, ExtractResource)]
#[extract_app(RenderApp)]
pub struct Occlusion(pub bool);

impl Default for Occlusion {
    fn default() -> Self {
        Self(true)
    }
}

#[derive(Resource, Clone, Copy, ExtractResource)]
#[extract_app(RenderApp)]
pub struct QuadCull(pub bool);

impl Default for QuadCull {
    fn default() -> Self {
        Self(true)
    }
}

#[derive(Resource, Clone, Copy, Debug, PartialEq, ExtractResource)]
#[extract_app(RenderApp)]
pub struct RenderDistance(pub u8);

impl Default for RenderDistance {
    fn default() -> Self {
        Self(u8::MAX)
    }
}

#[derive(Resource, Clone, Copy, Debug, PartialEq, ExtractResource)]
#[extract_app(RenderApp)]
pub struct WorldFog {
    pub color: [f32; 3],
    pub environmental: FogRamp,
    pub render_distance: FogRamp,
}

impl Default for WorldFog {
    fn default() -> Self {
        Self {
            color: [0.0; 3],
            environmental: FogRamp::NONE,
            render_distance: FogRamp::NONE,
        }
    }
}

pub type WorldView = (
    &'static ViewTarget,
    &'static ViewDepthStencilTexture,
    &'static ExtractedView,
    &'static ViewUniformOffset,
);

#[derive(SystemParam)]
pub(crate) struct FrameParams<'w> {
    pub(crate) pipeline_cache: Res<'w, PipelineCache>,
    pub(crate) mask: Res<'w, DrawMask>,
    pub(crate) occlusion: Res<'w, Occlusion>,
    pub(crate) counts: Res<'w, FrameCounts>,
    pub(crate) timestamps: Res<'w, PassTimestamps>,
}

#[derive(Resource)]
pub struct Terrain {
    pub(crate) budget: Arc<Budget>,
    pub(crate) arenas: Arenas,
    pub(crate) frame: Frame,
    pub(crate) binds: Bindings,
    pub(crate) list: DrawList,
    pub(crate) cull: Option<Cull>,
}

impl Terrain {
    #[must_use]
    pub fn view_layout() -> BindGroupLayoutDescriptor {
        TerrainViewEntries::layout()
    }

    #[must_use]
    pub fn draw_layout(path: RenderPath) -> BindGroupLayoutDescriptor {
        TerrainDrawEntries::layout(path)
    }

    #[must_use]
    pub fn view_bind_group_layout(&self) -> &BindGroupLayoutDescriptor {
        &self.binds.view_layout
    }

    #[must_use]
    pub fn draw_bind_group_layout(&self) -> &BindGroupLayoutDescriptor {
        &self.binds.draw_layout
    }

    pub fn view_bind_group(&self) -> &BindGroup {
        &self.binds.view
    }

    pub fn draw_bind_group(&self) -> &BindGroup {
        &self.binds.draw
    }

    pub fn draw_args(&self) -> Option<&Buffer> {
        self.cull.as_ref().map(Cull::args)
    }

    pub fn second_pass(&self, occlusion: &Occlusion, pipeline_cache: &PipelineCache) -> bool {
        occlusion.0
            && self
                .cull
                .as_ref()
                .is_some_and(|cull| cull.second_pass(&self.list, pipeline_cache))
    }

    pub fn write_cave_visibility(&self, queue: &RenderQueue, bits: &[u32]) {
        if let Some(cull) = &self.cull {
            queue.write_buffer(cull.cave(), 0, bytemuck::cast_slice(bits));
        }
    }

    pub(crate) fn rebuild_draw(
        &mut self,
        sprites: &Sprites,
        lightmap: &Lightmap,
        device: &RenderDevice,
        pipeline_cache: &PipelineCache,
    ) {
        self.binds.rebuild_draw(
            DrawInputs {
                arenas: &self.arenas,
                visible: self.cull.as_ref().map(Cull::visible),
                sprites,
                lightmap,
            },
            device,
            pipeline_cache,
        );
    }

    pub(crate) fn rebuild_params(
        &mut self,
        sprites: &Sprites,
        lightmap: &Lightmap,
        device: &RenderDevice,
        pipeline_cache: &PipelineCache,
    ) {
        if let Err(kind) = self.list.rebuild() {
            error!(
                ?kind,
                "cannot rebuild draw params with duplicate DrawKind; each kind owns one args row"
            );
            return;
        }
        let entries = self.list.visible_entries;
        let Some(cull) = self
            .cull
            .as_mut()
            .filter(|cull| !cull.holds_visible(entries))
        else {
            return;
        };
        cull.grow_visible(entries, device);
        cull.rebind(&self.arenas, device, pipeline_cache);
        self.rebuild_draw(sprites, lightmap, device, pipeline_cache);
    }
}

pub(crate) fn init_terrain(
    mut commands: Commands,
    budget: Res<TerrainBudget>,
    sprites: Res<Sprites>,
    lightmap: Res<Lightmap>,
    path: Res<RenderPath>,
    device: Res<RenderDevice>,
    asset_server: Res<AssetServer>,
    pipeline_cache: Res<PipelineCache>,
) {
    let (path, budget) = (*path, budget.0.clone());
    info!(?path, "terrain is drawn on this path");
    let arenas = Arenas::new(path, &budget, &device);
    let frame = Frame::new(&device);
    let cull = path.is_full().then(|| {
        Cull::new(
            &budget,
            &arenas,
            &TerrainViewEntries::layout(),
            &device,
            &asset_server,
            &pipeline_cache,
        )
    });
    let binds = Bindings::new(
        path,
        &frame,
        DrawInputs {
            arenas: &arenas,
            visible: cull.as_ref().map(Cull::visible),
            sprites: &sprites,
            lightmap: &lightmap,
        },
        &device,
        &pipeline_cache,
    );

    commands.insert_resource(Terrain {
        list: DrawList::new(),
        budget,
        arenas,
        frame,
        binds,
        cull,
    });
}

pub(crate) fn write_camera(
    If(terrain): If<Res<Terrain>>,
    hiz: Option<Res<Hiz>>,
    frame_view: Option<Res<WorldFrameView>>,
    views: Query<(&ExtractedView, &ExtractedCamera), With<Camera3d>>,
    occlusion: Res<Occlusion>,
    quad_cull: Res<QuadCull>,
    render_distance: Res<RenderDistance>,
    shade: Res<TerrainShade>,
    fog: Res<WorldFog>,
    queue: Res<RenderQueue>,
) {
    let Some(WorldFrameView(frame_view)) = frame_view.as_deref() else {
        return;
    };
    let section = frame_view.camera_section;
    let tint_origin = [
        -(section.x * SECTION_SIZE as i32).rem_euclid(terrain.budget.sprites.tint_size[0] as i32)
            as f32,
        -(section.z * SECTION_SIZE as i32).rem_euclid(terrain.budget.sprites.tint_size[1] as i32)
            as f32,
    ];
    queue.write_buffer(
        &terrain.frame.camera,
        0,
        bytemuck::bytes_of(&CameraUniform {
            clip_from_relative: frame_view.clip_from_relative.to_cols_array(),
            frustum: frame_view.frustum.map(|plane| plane.to_array()),
            section: section.to_array(),
            offset: frame_view.camera_offset.to_array(),
            tint_origin,
            tint_scale: [
                1.0 / terrain.budget.sprites.tint_size[0] as f32,
                1.0 / terrain.budget.sprites.tint_size[1] as f32,
            ],
            hiz_levels: hiz.filter(|_| occlusion.0).map_or(0, |hiz| hiz.levels()),
            viewport: frame_view.viewport.to_array(),
            raster_viewport: views
                .iter()
                .next()
                .and_then(|(_, camera)| camera.physical_target_size)
                .map_or(frame_view.viewport.to_array(), |size| {
                    size.as_vec2().to_array()
                }),
            quad_cull: u32::from(quad_cull.0),
            shade_table: face_shade::shader_index(shade.0),
            render_distance: u32::from(render_distance.0),
            fog_color: fog.color,
            fog_environmental: [fog.environmental.start, fog.environmental.end],
            fog_render_distance: [fog.render_distance.start, fog.render_distance.end],
            ..default()
        }),
    );
}

pub(crate) fn write_pyramid_levels(
    If(terrain): If<Res<Terrain>>,
    hiz: Option<Res<Hiz>>,
    occlusion: Res<Occlusion>,
    pipeline_cache: Res<PipelineCache>,
    If(mut levels): If<ResMut<PyramidLevels>>,
) {
    let next = hiz
        .filter(|_| terrain.second_pass(&occlusion, &pipeline_cache))
        .map_or(0, |hiz| hiz.levels());
    levels.set_if_neq(PyramidLevels(next));
}

const GROUP_VERTICES: u32 = GROUP_QUADS as u32 * VERTICES_PER_QUAD;
const GROUP_BYTES: u64 = size_of::<Group>() as u64;

pub fn draw_layer_group<'pass>(
    pass: &mut TrackedRenderPass<'pass>,
    terrain: &'pass Terrain,
    group: LayerGroup,
    row: DrawArgRow,
    mask: &DrawMask,
    pipeline_of: impl Fn(DrawKind) -> Option<&'pass RenderPipeline>,
) -> u32 {
    pass.set_bind_group(1, &terrain.binds.draw, &[]);
    let mut open = None;
    let mut draws = 0;
    for (index, draw) in terrain.list.drawn(group, mask) {
        let Some(pipeline) = pipeline_of(draw.kind) else {
            continue;
        };
        if open != Some(draw.kind) {
            if open.is_some() {
                pass.pop_debug_group();
            }
            pass.push_debug_group(draw.kind.label());
            open = Some(draw.kind);
        }
        pass.set_render_pipeline(pipeline);
        pass.set_bind_group(0, &terrain.binds.view, &[index as u32 * PARAMS_STRIDE]);
        match (&terrain.cull, terrain.arenas.groups.buffer()) {
            (Some(cull), _) => pass.draw_indirect(cull.args(), row.offset_bytes(draw.kind)),
            (None, Some(groups)) => {
                let first = u64::from(draw.first_group) * GROUP_BYTES;
                let end = first + u64::from(draw.group_count) * GROUP_BYTES;
                pass.set_vertex_buffer(0, groups.slice(first..end));
                pass.draw(0..GROUP_VERTICES, 0..draw.group_count);
            }
            (None, None) => continue,
        }
        draws += 1;
    }
    if open.is_some() {
        pass.pop_debug_group();
    }
    draws
}

pub(crate) fn cull_frame(
    _view: ViewQuery<WorldView>,
    terrain: Option<Res<Terrain>>,
    hiz: Option<Res<Hiz>>,
    frame: FrameParams,
    mut ctx: RenderContext,
) {
    let (Some(terrain), Some(hiz)) = (terrain.as_deref(), hiz.as_deref()) else {
        return;
    };
    let Some(cull) = &terrain.cull else {
        return;
    };
    cull.cull(
        CullInputs {
            binds: &terrain.binds,
            list: &terrain.list,
            hiz,
        },
        terrain.budget.sections,
        &frame.pipeline_cache,
        &frame.timestamps,
        &frame.mask,
        ctx.command_encoder(),
    );
}

pub(crate) fn build_occlusion(
    _view: ViewQuery<WorldView>,
    terrain: Option<Res<Terrain>>,
    hiz: Option<Res<Hiz>>,
    frame: FrameParams,
    mut ctx: RenderContext,
) {
    let (Some(terrain), Some(hiz)) = (terrain.as_deref(), hiz.as_deref()) else {
        return;
    };
    let Some(cull) = terrain
        .cull
        .as_ref()
        .filter(|_| frame.occlusion.0 && terrain.list.visible_entries != 0)
    else {
        return;
    };
    cull.cull_second(
        CullInputs {
            binds: &terrain.binds,
            list: &terrain.list,
            hiz,
        },
        &frame.pipeline_cache,
        &frame.timestamps,
        &frame.mask,
        ctx.command_encoder(),
    );
}
