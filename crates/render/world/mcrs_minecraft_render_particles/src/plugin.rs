use bevy::asset::embedded_asset;
use bevy::core_pipeline::schedule::Core3d;
use bevy::prelude::*;
use bevy::render::extract_resource::ExtractResourcePlugin;
use bevy::render::{ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};

use mcrs_minecraft_render_frame::{WorldFrameViewSystems, WorldPass};

use crate::pass::{
    ParticlePass, draw_particles, extract_particles, init_particle_pass,
    prepare_particle_bind_groups, prepare_particles,
};
use crate::pool::{ParticlePool, ParticleSettings};
use crate::textures::ParticleTextures;

const TICKS_PER_SECOND: f32 = 20.0;

pub struct ParticlesPlugin;

impl Plugin for ParticlesPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/particles.wgsl");
        embedded_asset!(app, "shaders/block_chips.wgsl");
        app.init_resource::<ParticleSettings>()
            .init_resource::<ParticlePool>()
            .init_resource::<ParticleTextures>()
            .add_plugins(ExtractResourcePlugin::<ParticleTextures>::default())
            .add_systems(
                Update,
                (
                    sync_particle_settings.run_if(resource_changed::<ParticleSettings>),
                    tick_particles.run_if(has_particles),
                ),
            );
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .add_systems(RenderStartup, init_particle_pass)
            .add_systems(ExtractSchedule, extract_particles)
            .add_systems(
                Render,
                (
                    prepare_particles
                        .in_set(RenderSystems::Prepare)
                        .after(WorldFrameViewSystems)
                        .run_if(resource_exists::<ParticlePass>),
                    prepare_particle_bind_groups
                        .in_set(RenderSystems::PrepareBindGroups)
                        .run_if(resource_exists::<ParticlePass>),
                ),
            )
            .add_systems(Core3d, draw_particles.in_set(WorldPass::ForwardParticles));
    }
}

fn has_particles(pool: Res<ParticlePool>) -> bool {
    !pool.is_empty()
}

fn sync_particle_settings(settings: Res<ParticleSettings>, mut pool: ResMut<ParticlePool>) {
    pool.set_level(settings.level);
}

fn tick_particles(time: Option<Res<Time>>, mut pool: ResMut<ParticlePool>) {
    let dt_secs = time.map_or(0.0, |time| time.delta_secs());
    pool.step_ticks(dt_secs * TICKS_PER_SECOND);
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::textures::{PARTICLE_TEXTURE_COUNT, PARTICLE_TEXTURE_PATHS, load_particle_textures};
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
    fn startup_does_not_load_particle_textures_until_requested() {
        let dir = Dir::default();
        let mut app = App::new();
        vanilla_source::register_source(&mut app, dir.clone());
        app.add_plugins((
            TaskPoolPlugin::default(),
            AssetPlugin::default(),
            ParticlesPlugin,
        ))
        .init_asset::<Image>()
        .register_asset_loader(StubPngLoader);
        app.update();

        let textures = app.world().resource::<ParticleTextures>();
        assert!(
            textures.handles.iter().all(Option::is_none),
            "Startup must not request particle textures before vanilla assets are ready"
        );

        app.world_mut()
            .run_system_cached(load_particle_textures)
            .unwrap();
        wait_until(&mut app, |world| {
            let server = world.resource::<AssetServer>();
            world
                .resource::<ParticleTextures>()
                .handles
                .iter()
                .all(|slot| {
                    slot.as_ref()
                        .is_some_and(|h| matches!(server.load_state(h.id()), LoadState::Failed(_)))
                })
        });

        for path in PARTICLE_TEXTURE_PATHS {
            dir.insert_asset(Path::new(path), vec![1u8]);
        }
        let before = app.world().resource::<ParticleTextures>().revision;
        app.world_mut()
            .run_system_cached(load_particle_textures)
            .unwrap();
        assert!(app.world().resource::<ParticleTextures>().revision > before);

        wait_until(&mut app, |world| {
            let server = world.resource::<AssetServer>();
            world
                .resource::<ParticleTextures>()
                .handles
                .iter()
                .all(|slot| {
                    slot.as_ref()
                        .is_some_and(|h| matches!(server.load_state(h.id()), LoadState::Loaded))
                })
        });

        let textures = app.world().resource::<ParticleTextures>();
        assert_eq!(textures.handles.len(), PARTICLE_TEXTURE_COUNT);
        for (handle, expected) in textures.handles.iter().zip(PARTICLE_TEXTURE_PATHS.iter()) {
            let path = handle.as_ref().unwrap().path().unwrap();
            assert_eq!(path.source().as_str(), Some(vanilla_source::SOURCE));
            assert_eq!(path.path().to_string_lossy().replace('\\', "/"), *expected);
        }
    }
}
