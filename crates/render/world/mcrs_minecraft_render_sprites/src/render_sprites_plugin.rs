use bevy::prelude::*;
use bevy::render::extract_resource::ExtractResourcePlugin;
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};

use mcrs_minecraft_render_frame::RenderFramePlugin;

use crate::sprite_animations::PinnedTick;
use crate::sprites::{SpriteBudget, SpritesSystems, init_sprites, write_animation_frames};
use crate::staging::{init_staging, recall_staging};

pub struct RenderSpritesPlugin {
    pub budget: SpriteBudget,
}

impl Plugin for RenderSpritesPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<RenderFramePlugin>() {
            app.add_plugins(RenderFramePlugin);
        }
        app.add_plugins(ExtractResourcePlugin::<PinnedTick>::default());

        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .insert_resource(self.budget)
            .add_systems(
                RenderStartup,
                (init_sprites.in_set(SpritesSystems), init_staging),
            )
            .add_systems(
                Render,
                (
                    write_animation_frames.in_set(RenderSystems::Prepare),
                    recall_staging.in_set(RenderSystems::Cleanup),
                ),
            );
    }
}
