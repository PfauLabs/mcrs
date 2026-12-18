use bevy::asset::embedded_asset;
use bevy::core_pipeline::schedule::Core3d;
use bevy::prelude::*;
use bevy::render::extract_resource::ExtractResourcePlugin;
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};

use mcrs_minecraft_render_frame::{WorldFrameViewSystems, WorldPass};

use crate::overlay_state::BlockOverlay;
use crate::pass::{OverlayPass, draw_block_overlay, init_pass, prepare, prepare_bind_groups};

pub struct BlockOverlayPlugin;

impl Plugin for BlockOverlayPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/block_outline.wgsl");
        embedded_asset!(app, "shaders/block_crack.wgsl");
        app.init_resource::<BlockOverlay>()
            .add_plugins(ExtractResourcePlugin::<BlockOverlay>::default());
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
                        .run_if(resource_exists::<OverlayPass>)
                        .run_if(resource_exists::<BlockOverlay>),
                    prepare_bind_groups
                        .in_set(RenderSystems::PrepareBindGroups)
                        .run_if(resource_exists::<OverlayPass>)
                        .run_if(resource_exists::<BlockOverlay>),
                ),
            )
            .add_systems(Core3d, draw_block_overlay.in_set(WorldPass::ForwardOverlay));
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::overlay_state::{DESTROY_STAGE_COUNT, DESTROY_STAGE_PATHS, load_destroy_stages};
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
    fn startup_does_not_load_destroy_stages_until_requested() {
        let dir = Dir::default();
        let mut app = App::new();
        vanilla_source::register_source(&mut app, dir.clone());
        app.add_plugins((
            TaskPoolPlugin::default(),
            AssetPlugin::default(),
            BlockOverlayPlugin,
        ))
        .init_asset::<Image>()
        .register_asset_loader(StubPngLoader);
        app.update();

        let overlay = app.world().resource::<BlockOverlay>();
        assert!(
            overlay.destroy_stages.iter().all(Option::is_none),
            "Startup must not request destroy stages before vanilla assets are ready"
        );

        app.world_mut()
            .run_system_cached(load_destroy_stages)
            .unwrap();
        wait_until(&mut app, |world| {
            let server = world.resource::<AssetServer>();
            world
                .resource::<BlockOverlay>()
                .destroy_stages
                .iter()
                .all(|slot| {
                    slot.as_ref()
                        .is_some_and(|h| matches!(server.load_state(h.id()), LoadState::Failed(_)))
                })
        });

        for path in DESTROY_STAGE_PATHS {
            dir.insert_asset(Path::new(path), vec![1u8]);
        }
        let before = app.world().resource::<BlockOverlay>().revision;
        app.world_mut()
            .run_system_cached(load_destroy_stages)
            .unwrap();
        assert!(app.world().resource::<BlockOverlay>().revision > before);

        wait_until(&mut app, |world| {
            let server = world.resource::<AssetServer>();
            world
                .resource::<BlockOverlay>()
                .destroy_stages
                .iter()
                .all(|slot| {
                    slot.as_ref()
                        .is_some_and(|h| matches!(server.load_state(h.id()), LoadState::Loaded))
                })
        });

        let overlay = app.world().resource::<BlockOverlay>();
        assert_eq!(overlay.destroy_stages.len(), DESTROY_STAGE_COUNT);
        for (handle, expected) in overlay
            .destroy_stages
            .iter()
            .zip(DESTROY_STAGE_PATHS.iter())
        {
            let path = handle.as_ref().unwrap().path().unwrap();
            assert_eq!(path.source().as_str(), Some(vanilla_source::SOURCE));
            assert_eq!(path.path().to_string_lossy().replace('\\', "/"), *expected);
        }
    }
}
