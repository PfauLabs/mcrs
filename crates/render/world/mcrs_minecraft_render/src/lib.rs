#![recursion_limit = "256"]

mod arenas;
mod attachment;
mod binds;
mod color_attachment;
mod cull;
pub mod cull_bindings;
mod draws;
mod fit_deferred_frame;
mod gbuffer;
pub mod gbuffer_bindings;
mod hiz;
pub mod hiz_bindings;
mod improved_transparency;
mod layer;
mod lightmap;
mod model_depth_bias;
pub mod name_tag;
mod panorama;
mod pass;
mod pipeline;
mod present;
mod pyramid_levels;
mod reconstruct;
#[cfg(test)]
mod shader_layout;
#[cfg(test)]
mod shader_layout_emit;
mod shared_types;
mod show;
mod show_bindings;
pub mod sky;
mod sky_bindings;
mod sprite_animations;
mod sprites;
mod staging;
mod stats;
mod terrain;
pub mod terrain_bindings;
mod texture;
mod transparency_bindings;
mod transparency_targets;
mod upload;
mod views;
mod words;
mod world_fog;
mod world_image;
pub mod world_text;
pub mod world_text_bindings;

use std::sync::Arc;
use std::time::Duration;

use bevy::core_pipeline::core_3d::{CORE_3D_DEPTH_FORMAT, main_opaque_pass_3d};
use bevy::core_pipeline::schedule::Core3d;
use bevy::ecs::schedule::ScheduleCleanupPolicy;
use bevy::prelude::*;
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::render_resource::TextureFormat;
use bevy::render::renderer::{RenderAdapter, RenderDevice};
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};

use mcrs_minecraft_mesh_format::DrawKind;
use mcrs_minecraft_render_frame::{
    RenderFramePlugin, RenderPath, WorldFrameViewSystems, WorldLightSystems, WorldPass,
};

pub use arenas::Placement;
pub use gbuffer::DeferredFrame;
pub use hiz::Hiz;
pub use improved_transparency::ImprovedTransparency;
pub use layer::LayerGroup;
pub use lightmap::Lightmap;
pub use panorama::{
    CUBE_FACES, PanoramaDraw, PanoramaImages, PanoramaPass, PanoramaPlugin, PanoramaView,
};
pub use pass::draw_layer_group;
pub use pipeline::{TERRAIN_PIPELINES, terrain_slot, world_shader_defs};
pub use pyramid_levels::PyramidLevels;
pub use shared_types::{
    CameraUniform, DrawArgRow, DrawArgs, Params, SectionDesc, SkyUniform, SpriteEntry,
};
pub use show::{DepthDisplay, DepthSource};
pub use sprites::Sprites;
pub use stats::{FrameCounts, VERTICES_PER_QUAD, args_reset};
pub use terrain::Terrain;
pub use upload::{Upload, Uploads};
pub use views::{DebugView, DebugViews, SelectedView};
pub use words::Words;
pub use world_fog::WorldFog;

const _: () = assert!(matches!(CORE_3D_DEPTH_FORMAT, TextureFormat::Depth32Float));

pub const QUAD_BYTES: usize = mcrs_minecraft_mesh_format::pack::QUAD_WORDS * 4;
pub const MODEL_BYTES: usize = 4 * 3 * 4;
pub const FACE_BYTES: usize = mcrs_minecraft_mesh_format::pack::FACE_WORDS * 4;
pub(crate) const VISIBLE_BYTES: usize = 8;

pub struct Budget {
    pub quads: usize,
    pub models: usize,
    pub faces: usize,
    pub groups: usize,
    pub sections: usize,
    pub upload: usize,
    pub upload_time: Duration,
    pub tint_size: [u32; 2],
}

pub struct AtlasUpdate {
    pub size: u32,
    pub layers: u32,
    pub first: u32,
    pub mips: Vec<Vec<u8>>,
}

#[derive(Copy, Clone, Default, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct Animation {
    pub first_layer: u32,
    pub count: u32,
    pub frametime: u32,
    pub interpolate: u32,
}

pub const STILL: u32 = u32::MAX;

pub struct SpriteUpload {
    pub atlases: Vec<AtlasUpdate>,
    pub table_from: u32,
    pub table: Vec<SpriteEntry>,
    pub animations: Vec<Animation>,
}

#[derive(Resource, Clone, Copy, ExtractResource)]
#[extract_app(RenderApp)]
pub struct DrawMask(pub u32);

impl DrawMask {
    pub(crate) const ALL: u32 = (1 << DrawKind::COUNT) - 1;

    fn drawn(&self, kind: DrawKind) -> bool {
        self.0 & (1 << kind.index()) != 0
    }
}

impl Default for DrawMask {
    fn default() -> Self {
        Self(Self::ALL)
    }
}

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

#[derive(Resource, Clone, Copy, ExtractResource)]
#[extract_app(RenderApp)]
pub struct PinnedTick(pub i64);

#[derive(Resource, Deref)]
struct TerrainBudget(Arc<Budget>);

fn embed_shaders(app: &mut App) {
    use bevy::shader::load_shader_library;
    load_shader_library!(app, "shaders/include/fields.wesl");
    load_shader_library!(app, "shaders/include/words.wesl");
    load_shader_library!(app, "shaders/include/section_layout.wesl");
    load_shader_library!(app, "shaders/include/section.wesl");
    load_shader_library!(app, "shaders/include/frame.wesl");
    load_shader_library!(app, "shaders/include/fog.wesl");
    load_shader_library!(app, "shaders/include/sky.wesl");
    load_shader_library!(app, "shaders/include/sky_layout.wesl");
    load_shader_library!(app, "shaders/include/quad.wesl");
    load_shader_library!(app, "shaders/include/quad_coverage.wesl");
    load_shader_library!(app, "shaders/include/lightmap.wesl");
    load_shader_library!(app, "shaders/include/sprites_layout.wesl");
    load_shader_library!(app, "shaders/include/terrain_layout.wesl");
    load_shader_library!(app, "shaders/include/terrain_bindings.wesl");
    load_shader_library!(app, "shaders/include/lighting.wesl");
    load_shader_library!(app, "shaders/include/surface.wesl");
    load_shader_library!(app, "shaders/include/depth.wesl");
    load_shader_library!(app, "shaders/include/cull_layout.wesl");
    load_shader_library!(app, "shaders/include/deferred.wesl");
    load_shader_library!(app, "shaders/include/reconstruct.wesl");
    load_shader_library!(app, "shaders/include/gbuffer_layout.wesl");
    load_shader_library!(app, "shaders/include/gbuffer_views_layout.wesl");
    load_shader_library!(app, "shaders/include/transparency_layout.wesl");
    load_shader_library!(app, "shaders/include/transparency.wesl");
    load_shader_library!(app, "shaders/include/hiz_layout.wesl");
    load_shader_library!(app, "shaders/include/present_layout.wesl");
    load_shader_library!(app, "shaders/include/show_layout.wesl");
    load_shader_library!(app, "shaders/include/world_text_layout.wesl");
    bevy::asset::embedded_asset!(app, "shaders/core/greedy.wesl");
    bevy::asset::embedded_asset!(app, "shaders/core/model.wesl");
    bevy::asset::embedded_asset!(app, "shaders/core/cull.wesl");
    bevy::asset::embedded_asset!(app, "shaders/core/hiz.wesl");
    bevy::asset::embedded_asset!(app, "shaders/core/show.wesl");
    bevy::asset::embedded_asset!(app, "shaders/core/lighting_pass.wesl");
    bevy::asset::embedded_asset!(app, "shaders/core/gbuffer_views.wesl");
    bevy::asset::embedded_asset!(app, "shaders/core/present.wesl");
}

pub struct TerrainPlugin {
    pub budget: Arc<Budget>,
    pub uploads: Uploads,
}

impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<RenderFramePlugin>() {
            app.add_plugins(RenderFramePlugin);
        }
        embed_shaders(app);
        app.add_plugins(world_text::WorldTextPlugin);
        app.add_plugins(name_tag::NameTagRenderPlugin);

        app.init_resource::<Occlusion>()
            .init_resource::<QuadCull>()
            .init_resource::<RenderDistance>()
            .init_resource::<WorldFog>()
            .init_resource::<ImprovedTransparency>()
            .init_resource::<DrawMask>()
            .init_resource::<DebugViews>()
            .init_resource::<SelectedView>()
            .add_plugins(ExtractResourcePlugin::<SelectedView>::default())
            .add_plugins(ExtractResourcePlugin::<Occlusion>::default())
            .add_plugins(ExtractResourcePlugin::<QuadCull>::default())
            .add_plugins(ExtractResourcePlugin::<RenderDistance>::default())
            .add_plugins(ExtractResourcePlugin::<WorldFog>::default())
            .add_plugins(ExtractResourcePlugin::<ImprovedTransparency>::default())
            .add_plugins(ExtractResourcePlugin::<DrawMask>::default())
            .add_plugins(ExtractResourcePlugin::<PinnedTick>::default());

        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .insert_resource(TerrainBudget(self.budget.clone()))
            .insert_resource(self.uploads.clone())
            .init_resource::<FrameCounts>()
            .init_resource::<pipeline::DeferredPipelines>()
            .add_systems(
                RenderStartup,
                (
                    terrain::init_terrain,
                    hiz::init_hiz,
                    pipeline::init_shaders,
                    show::init_depth_display,
                ),
            )
            .add_systems(
                Render,
                (
                    pass::drop_unused_bins
                        .run_if(pass::has_unused_bins)
                        .in_set(RenderSystems::Prepare),
                    lightmap::write_lightmap
                        .in_set(RenderSystems::Prepare)
                        .after(WorldLightSystems),
                    terrain::write_animation_frames.in_set(RenderSystems::Prepare),
                    terrain::write_camera
                        .after(WorldFrameViewSystems)
                        .in_set(RenderSystems::Prepare),
                    pipeline::prepare_deferred_pipelines.in_set(RenderSystems::Prepare),
                    (
                        fit_deferred_frame::fit_deferred_frame,
                        reconstruct::write_lighting_uniform,
                    )
                        .chain()
                        .in_set(RenderSystems::PrepareBindGroups),
                    staging::recall_staging.in_set(RenderSystems::Cleanup),
                ),
            )
            .add_systems(
                Core3d,
                (
                    pass::upload_frame.in_set(WorldPass::Upload),
                    hiz::fit_hiz.in_set(WorldPass::Upload),
                    terrain::write_pyramid_levels
                        .after(WorldPass::Upload)
                        .before(WorldPass::Cull),
                    pass::cull_frame
                        .in_set(WorldPass::Cull)
                        .run_if(pipeline::frame_ready)
                        .run_if(pipeline::full_path),
                    pass::draw_gbuffer
                        .in_set(WorldPass::Opaque)
                        .run_if(pipeline::frame_ready),
                    pass::build_occlusion
                        .in_set(WorldPass::Occlusion)
                        .run_if(pipeline::frame_ready)
                        .run_if(pipeline::full_path),
                    pass::draw_gbuffer_second
                        .in_set(WorldPass::OpaqueSecond)
                        .run_if(pipeline::frame_ready)
                        .run_if(pipeline::full_path),
                    pass::draw_lighting
                        .in_set(WorldPass::Lighting)
                        .run_if(pipeline::frame_ready),
                    pass::draw_forward_deferred
                        .in_set(WorldPass::Forward)
                        .run_if(pipeline::frame_ready)
                        .run_if(pass::draws_forward),
                    present::present
                        .in_set(WorldPass::Forward)
                        .after(pass::draw_forward_deferred)
                        .run_if(pipeline::frame_ready),
                ),
            );
        if let Err(error) = render_app.remove_systems_in_set(
            Core3d,
            main_opaque_pass_3d,
            ScheduleCleanupPolicy::RemoveSystemsOnly,
        ) {
            error!("bevy's opaque pass stays in the 3d core pipeline: {error}");
        }
    }

    fn finish(&self, app: &mut App) {
        let world = app.world();
        let full = match (
            world.get_resource::<RenderDevice>(),
            world.get_resource::<RenderAdapter>(),
        ) {
            (Some(device), Some(adapter)) => RenderPath::of(device, adapter).is_full(),
            _ => false,
        };
        let occlusion = world.resource::<Occlusion>().0 && full;
        let mut views = app.world_mut().resource_mut::<DebugViews>();
        let deferred = views::DeferredViews::register(&mut views, occlusion);
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.insert_resource(deferred);
        }
    }
}
