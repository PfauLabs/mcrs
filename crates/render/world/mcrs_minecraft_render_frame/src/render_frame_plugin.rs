use bevy::core_pipeline::schedule::Core3d;
use bevy::prelude::*;
use bevy::render::extract_resource::ExtractResourcePlugin;
use bevy::render::renderer::{RenderAdapter, RenderDevice};
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::shader::{Shader, load_shader_library};

use mcrs_minecraft_render_format::{GBUFFER_ENCODE_WGSL, VISIBILITY_WGSL};

use crate::camera_medium::{ActiveCameraMedium, CameraWorldPosition, UnderwaterOverlayActive};
use crate::camera_origin::CameraOrigin;
use crate::render_path::RenderPath;
use crate::terrain_shade::TerrainShade;
use crate::timestamps::PassTimestamps;
use crate::video_options::{Brightness, ImprovedFog, ImprovedTransparency};
use crate::world_frame_view::{WorldFrameViewSystems, write_frame_view};
use crate::world_pass::WorldPass;

const FORMAT_SHADERS: [(&str, &str); 2] = [
    (
        GBUFFER_ENCODE_WGSL,
        "embedded://mcrs_minecraft_render_format/shaders/gbuffer_encode.wesl",
    ),
    (
        VISIBILITY_WGSL,
        "embedded://mcrs_minecraft_render_format/shaders/visibility.wesl",
    ),
];

pub struct RenderFramePlugin;

impl Plugin for RenderFramePlugin {
    fn build(&self, app: &mut App) {
        load_shader_library!(app, "shaders/finish.wesl");
        if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() {
            for (source, path) in FORMAT_SHADERS {
                core::mem::forget(shaders.add(Shader::from_wesl(source, path)));
            }
        }

        app.init_resource::<ActiveCameraMedium>()
            .init_resource::<CameraWorldPosition>()
            .init_resource::<UnderwaterOverlayActive>()
            .init_resource::<CameraOrigin>()
            .init_resource::<TerrainShade>()
            .init_resource::<Brightness>()
            .init_resource::<ImprovedTransparency>()
            .init_resource::<ImprovedFog>()
            .add_plugins(ExtractResourcePlugin::<ActiveCameraMedium>::default())
            .add_plugins(ExtractResourcePlugin::<UnderwaterOverlayActive>::default())
            .add_plugins(ExtractResourcePlugin::<CameraOrigin>::default())
            .add_plugins(ExtractResourcePlugin::<TerrainShade>::default())
            .add_plugins(ExtractResourcePlugin::<Brightness>::default())
            .add_plugins(ExtractResourcePlugin::<ImprovedTransparency>::default())
            .add_plugins(ExtractResourcePlugin::<ImprovedFog>::default());

        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_resource::<PassTimestamps>()
            .configure_sets(Core3d, WorldPass::order())
            .add_systems(
                Render,
                write_frame_view
                    .in_set(WorldFrameViewSystems)
                    .in_set(RenderSystems::Prepare),
            );
    }

    fn finish(&self, app: &mut App) {
        let world = app.world();
        let path = if let (Some(device), Some(adapter)) = (
            world.get_resource::<RenderDevice>(),
            world.get_resource::<RenderAdapter>(),
        ) {
            RenderPath::of(device, adapter)
        } else {
            warn!(
                "the render frame plugin finished before the renderer: drawing on the minimal path"
            );
            RenderPath::Minimal
        };
        app.insert_resource(path);
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.insert_resource(path);
        }
    }
}
