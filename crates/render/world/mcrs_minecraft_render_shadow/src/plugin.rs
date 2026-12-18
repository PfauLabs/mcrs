use bevy::asset::embedded_asset;
use bevy::core_pipeline::schedule::Core3d;
use bevy::prelude::*;
use bevy::render::extract_resource::ExtractResourcePlugin;
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};

use mcrs_minecraft_render_frame::{WorldFrameViewSystems, WorldPass};

use crate::pass::{
    ShadowPass, draw_entity_shadows, init_shadow_pass, prepare_shadow_bind_groups, prepare_shadows,
};
use crate::shadow::{EntityShadows, ShadowSettings};

pub struct EntityShadowPlugin;

impl Plugin for EntityShadowPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/entity_shadow.wgsl");
        app.init_resource::<ShadowSettings>()
            .init_resource::<EntityShadows>()
            .add_plugins((
                ExtractResourcePlugin::<ShadowSettings>::default(),
                ExtractResourcePlugin::<EntityShadows>::default(),
            ));
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .add_systems(RenderStartup, init_shadow_pass)
            .add_systems(
                Render,
                (
                    prepare_shadows
                        .in_set(RenderSystems::Prepare)
                        .after(WorldFrameViewSystems)
                        .run_if(resource_exists::<ShadowPass>)
                        .run_if(resource_exists::<EntityShadows>),
                    prepare_shadow_bind_groups
                        .in_set(RenderSystems::PrepareBindGroups)
                        .run_if(resource_exists::<ShadowPass>)
                        .run_if(resource_exists::<EntityShadows>),
                ),
            )
            .add_systems(
                Core3d,
                draw_entity_shadows.in_set(WorldPass::ForwardOverlay),
            );
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::shadow::{SHADOW_TEXTURE_PATH, load_shadow_texture};
    use bevy::asset::io::Reader;
    use bevy::asset::io::memory::Dir;
    use bevy::asset::{AssetLoader, AssetPlugin, LoadContext, LoadState};
    use bevy::reflect::TypePath;
    use mcrs_minecraft_resource_set::vanilla_source;

    #[derive(Default, TypePath)]
    struct StubPngLoader;

    impl AssetLoader for StubPngLoader {
        type Asset = Image;
        type Settings = ();
        type Error = std::io::Error;

        async fn load(
            &self,
            reader: &mut dyn Reader,
            _settings: &Self::Settings,
            _load_context: &mut LoadContext<'_>,
        ) -> Result<Self::Asset, Self::Error> {
            let mut bytes = Vec::new();
            reader.read_to_end(&mut bytes).await?;
            Ok(Image::default())
        }

        fn extensions(&self) -> &[&str] {
            &["png"]
        }
    }

    fn wait_until(app: &mut App, mut predicate: impl FnMut(&World) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !predicate(app.world()) {
            assert!(Instant::now() < deadline, "timed out waiting for assets");
            app.update();
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn startup_does_not_load_shadow_texture_until_requested() {
        let dir = Dir::default();
        let mut app = App::new();
        vanilla_source::register_source(&mut app, dir.clone());
        app.add_plugins((
            TaskPoolPlugin::default(),
            AssetPlugin::default(),
            EntityShadowPlugin,
        ))
        .init_asset::<Image>()
        .register_asset_loader(StubPngLoader);
        app.update();

        assert!(
            app.world()
                .resource::<EntityShadows>()
                .shadow_texture
                .is_none(),
            "Startup must not request shadow.png before vanilla assets are ready"
        );

        app.world_mut()
            .run_system_cached(load_shadow_texture)
            .unwrap();
        wait_until(&mut app, |world| {
            let server = world.resource::<AssetServer>();
            world
                .resource::<EntityShadows>()
                .shadow_texture
                .as_ref()
                .is_some_and(|h| matches!(server.load_state(h.id()), LoadState::Failed(_)))
        });

        dir.insert_asset(Path::new(SHADOW_TEXTURE_PATH), vec![1u8]);
        let before = app.world().resource::<EntityShadows>().revision;
        app.world_mut()
            .run_system_cached(load_shadow_texture)
            .unwrap();
        assert!(app.world().resource::<EntityShadows>().revision > before);

        wait_until(&mut app, |world| {
            let server = world.resource::<AssetServer>();
            world
                .resource::<EntityShadows>()
                .shadow_texture
                .as_ref()
                .is_some_and(|h| matches!(server.load_state(h.id()), LoadState::Loaded))
        });

        let handle = app
            .world()
            .resource::<EntityShadows>()
            .shadow_texture
            .as_ref()
            .unwrap();
        let path = handle.path().unwrap();
        assert_eq!(path.source().as_str(), Some(vanilla_source::SOURCE));
        assert_eq!(
            path.path().to_string_lossy().replace('\\', "/"),
            SHADOW_TEXTURE_PATH
        );
    }
}
