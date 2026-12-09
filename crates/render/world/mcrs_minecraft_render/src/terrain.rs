use std::sync::Arc;

use bevy::prelude::*;
use bevy::render::camera::ExtractedCamera;
use bevy::render::render_resource::{BindGroup, BindGroupLayoutDescriptor, Buffer, PipelineCache};
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::view::ExtractedView;
use mcrs_minecraft_mesh_format::face_shade;
use mcrs_minecraft_mesh_format::pack::SECTION_SIZE;

use super::arenas::Arenas;
use super::binds::Frame;
use super::binds::{Bindings, DrawInputs};
use super::cull::Cull;
use super::draws::DrawList;
use super::hiz::Hiz;
use super::lightmap::Lightmap;
use super::pyramid_levels::PyramidLevels;
use super::sprite_animations::TICKS_PER_SECOND;
use super::sprites::Sprites;
use super::staging::Staging;
use super::{Budget, Occlusion, PinnedTick, QuadCull, RenderDistance, TerrainBudget, WorldFog};
use mcrs_minecraft_render_frame::{RenderPath, TerrainShade, WorldFrameView};
use mcrs_minecraft_render_layout::CameraUniform;

#[derive(Resource)]
pub struct Terrain {
    pub(super) budget: Arc<Budget>,
    pub(super) arenas: Arenas,
    pub(super) frame: Frame,
    pub(super) binds: Bindings,
    pub(super) list: DrawList,
    pub(super) cull: Option<Cull>,
}

impl Terrain {
    pub fn view_layout(&self) -> &BindGroupLayoutDescriptor {
        &self.binds.view_layout
    }

    pub fn draw_layout(&self) -> &BindGroupLayoutDescriptor {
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

    pub(super) fn rebuild_draw(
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

pub(super) fn init_terrain(
    mut commands: Commands,
    budget: Res<TerrainBudget>,
    path: Res<RenderPath>,
    device: Res<RenderDevice>,
    asset_server: Res<AssetServer>,
    pipeline_cache: Res<PipelineCache>,
) {
    let (path, budget) = (*path, budget.0.clone());
    info!(?path, "terrain is drawn on this path");
    let arenas = Arenas::new(path, &budget, &device);
    let frame = Frame::new(&device);
    let sprites = Sprites::new(path, budget.tint_size, &device);
    let lightmap = Lightmap::new(&device);
    let cull = path.is_full().then(|| {
        Cull::new(
            &budget,
            &arenas,
            &super::terrain_bindings::terrain_view::layout(),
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

    commands.insert_resource(Staging::new(&device, budget.upload));
    commands.insert_resource(Terrain {
        list: DrawList::new(),
        budget,
        arenas,
        frame,
        binds,
        cull,
    });
    commands.insert_resource(sprites);
    commands.insert_resource(lightmap);
    commands.insert_resource(PyramidLevels::default());
}

pub(super) fn write_animation_frames(
    If(mut sprites): If<ResMut<Sprites>>,
    time: Res<Time>,
    pinned: Option<Res<PinnedTick>>,
    queue: Res<RenderQueue>,
) {
    let ticks = match pinned {
        Some(pinned) => pinned.0 as f64,
        None => time.elapsed_secs_f64() * TICKS_PER_SECOND,
    };
    let Sprites {
        frames, animations, ..
    } = &mut *sprites;
    animations.advance(ticks, frames, &queue);
}

pub(super) fn write_camera(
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
        -(section.x * SECTION_SIZE as i32).rem_euclid(terrain.budget.tint_size[0] as i32) as f32,
        -(section.z * SECTION_SIZE as i32).rem_euclid(terrain.budget.tint_size[1] as i32) as f32,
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
                1.0 / terrain.budget.tint_size[0] as f32,
                1.0 / terrain.budget.tint_size[1] as f32,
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

pub(super) fn write_pyramid_levels(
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
