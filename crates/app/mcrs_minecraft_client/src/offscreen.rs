use std::time::Duration;

use bevy::camera::{ImageRenderTarget, RenderTarget};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::ui::IsDefaultUiCamera;
use bevy::window::PrimaryWindow;
use mcrs_minecraft_gui_render::GuiCamera;

use mcrs_minecraft_client_camera::PlayerCamera;

pub const OFFSCREEN_FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);

pub struct OffscreenPlugin;

impl Plugin for OffscreenPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostStartup, aim_at_offscreen_image);
    }
}

fn aim_at_offscreen_image(
    mut commands: Commands,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(Entity, &mut RenderTarget), With<PlayerCamera>>,
    mut images: ResMut<Assets<Image>>,
) {
    let size = window.physical_size().max(UVec2::ONE);
    let (entity, mut target) = camera.into_inner();
    aim_at_image(size, &mut target, &mut images);
    commands
        .entity(entity)
        .insert((GuiCamera, IsDefaultUiCamera));
    info!(?size, "drawing the game off screen");
}

pub(crate) fn aim_at_image(
    size: UVec2,
    target: &mut RenderTarget,
    images: &mut Assets<Image>,
) -> Handle<Image> {
    let handle = images.add(Image::new_target_texture(
        size.x,
        size.y,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    *target = RenderTarget::Image(ImageRenderTarget {
        handle: handle.clone(),
        scale_factor: 1.0,
    });
    handle
}
