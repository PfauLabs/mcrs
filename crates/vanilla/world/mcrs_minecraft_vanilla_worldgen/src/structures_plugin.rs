use std::collections::BTreeSet;

use bevy_app::{App, AppExit, Plugin};
use bevy_asset::AssetServer;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_dimension::refuse_start;
use mcrs_minecraft_engine_world::DimensionBuilders;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_vanilla_worldgen_noise::{NoiseWorldgenPlugin, read_templates};
use mcrs_minecraft_worldgen_generator::world_tables::WorldStructures;
use tracing::error;

use crate::saved_monuments::build_monument_world;

#[derive(Clone, Copy, Debug, Default)]
pub struct StructuresPlugin;

impl Plugin for StructuresPlugin {
    fn build(&self, app: &mut App) {
        let mut builders = app.world_mut().get_resource_or_init::<DimensionBuilders>();
        builders.share::<Baked<WorldStructures>>();
        builders.add(build_monument_world);
    }

    fn finish(&self, app: &mut App) {
        if !app.is_plugin_added::<NoiseWorldgenPlugin>() {
            return;
        }
        let world = app.world();
        let (Some(registries), Some(blocks), Some(asset_server)) = (
            world.get_resource::<CurrentRegistries>(),
            world.get_resource::<Blocks>(),
            world.get_resource::<AssetServer>(),
        ) else {
            refuse_start(app, self.name(), "ServerCorePlugin");
            return;
        };
        let templates = |names: &BTreeSet<_>| read_templates(asset_server, names);
        match WorldStructures::freeze(registries, blocks, &templates) {
            Ok(structures) => {
                app.insert_resource(Baked::new(structures));
            }
            Err(error) => {
                error!("{error}");
                app.world_mut().write_message(AppExit::error());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_app::TaskPoolPlugin;
    use bevy_asset::io::AssetSourceId;
    use bevy_asset::io::memory::{Dir, MemoryAssetReader};
    use bevy_asset::{AssetApp, AssetPlugin, io::AssetSourceBuilder};
    use mcrs_minecraft_assets::packs::{PackLayering, layered_reader};
    use mcrs_minecraft_biome::source::BiomeSource;
    use mcrs_minecraft_client_jar::installed_vanilla;
    use mcrs_minecraft_datapack::{DirectoryEntry, DirectoryPacks, PackSource, ReadError};
    use mcrs_minecraft_engine_columns::HeightmapPredicatesPlugin;
    use mcrs_minecraft_registries::Registries;
    use mcrs_minecraft_registry_fixtures::{blocks, load_registries};
    use mcrs_minecraft_registry_load::RegistryAdditions;
    use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
    use mcrs_minecraft_resource_id::Resolver;
    use mcrs_minecraft_world_preset::dimension::StructureGeneration;
    use mcrs_minecraft_worldgen_builtin::add_vanilla_worldgen;
    use mcrs_minecraft_worldgen_fixtures::template;
    use mcrs_minecraft_worldgen_generator::world_tables::StructureSource;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    struct WithExtraPack {
        base: DirectoryPacks,
        files: Vec<(String, Vec<u8>)>,
    }

    impl PackSource for WithExtraPack {
        fn read(&self, path: &str) -> Result<Vec<u8>, ReadError> {
            match self.files.iter().find(|(file, _)| file == path) {
                Some((_, bytes)) => Ok(bytes.clone()),
                None => self.base.read(path),
            }
        }

        fn list(&self, directory: &str) -> Result<Vec<DirectoryEntry>, ReadError> {
            let mut listed = self.base.list(directory)?;
            let prefix = format!("{directory}/");
            for (path, _) in &self.files {
                let Some(rest) = path.strip_prefix(&prefix) else {
                    continue;
                };
                let (name, directory) = match rest.split_once('/') {
                    Some((name, _)) => (name, true),
                    None => (rest, false),
                };
                if !listed.iter().any(|entry| entry.name == name) {
                    listed.push(DirectoryEntry {
                        name: name.to_owned(),
                        directory,
                    });
                }
            }
            Ok(listed)
        }
    }

    fn extra_pack() -> Vec<(String, Vec<u8>)> {
        let element = |template: &str| {
            format!(
                r#"{{"weight":1,"element":{{"element_type":"minecraft:single_pool_element","location":"{template}","processors":"minecraft:empty","projection":"rigid"}}}}"#
            )
        };
        let pool = format!(
            r#"{{"fallback":"minecraft:empty","elements":[{},{}]}}"#,
            element("example:house"),
            element("example:missing")
        );
        let metadata = std::fs::read(assets().join("mcrs/datapacks/beta/pack.mcmeta")).unwrap();
        let house = template(&id("minecraft:igloo/top")).unwrap();
        [
            ("pack.mcmeta", metadata),
            ("example/worldgen/template_pool/camp.json", pool.into_bytes()),
            (
                "example/worldgen/structure/camp.json",
                br#"{"type":"minecraft:jigsaw","biomes":"minecraft:the_void","spawn_overrides":{},"step":"surface_structures","start_pool":"example:camp","size":1,"start_height":{"absolute":0},"max_distance_from_center":80,"use_expansion_hack":false}"#
                    .to_vec(),
            ),
            (
                "example/worldgen/structure_set/camps.json",
                br#"{"structures":[{"structure":"example:camp","weight":1}],"placement":{"type":"minecraft:random_spread","salt":1,"spacing":2,"separation":1}}"#
                    .to_vec(),
            ),
            ("example/structure/house.nbt", house),
        ]
        .map(|(path, bytes)| (format!("mcrs/datapacks/extra/{path}"), bytes))
        .into()
    }

    fn assets() -> PathBuf {
        std::fs::canonicalize("../../../..").unwrap().join("assets")
    }

    fn id(name: &str) -> ResourceLocationBuf {
        ResourceLocationBuf::read(name).unwrap()
    }

    fn fixed_void(registries: &Registries) -> BiomeSource {
        BiomeSource::Fixed {
            biome: registries
                .id(&"minecraft:the_void".parse().unwrap())
                .unwrap(),
        }
    }

    fn void_world(plugins: impl FnOnce(&mut App)) -> App {
        let files = extra_pack();
        let root = Dir::default();
        for (path, bytes) in &files {
            root.insert_asset(Path::new(path), bytes.clone());
        }
        let source = WithExtraPack {
            base: DirectoryPacks::new(assets(), installed_vanilla().unwrap().clone()),
            files,
        };
        let mut additions = RegistryAdditions::default();
        add_vanilla_worldgen(&mut additions).unwrap();
        additions.local_packs.push("extra".to_owned());
        let (registries, _) =
            load_registries(&source, additions).unwrap_or_else(|error| panic!("{error}"));

        let mut app = App::new();
        app.register_asset_source(
            AssetSourceId::Default,
            AssetSourceBuilder::new(move || {
                let layering = PackLayering {
                    local_packs: vec!["extra".to_owned()],
                    builtin: |_| None,
                };
                layered_reader(
                    Box::new(MemoryAssetReader { root: root.clone() }),
                    &layering,
                )
            }),
        );
        app.add_plugins((
            TaskPoolPlugin::default(),
            AssetPlugin {
                watch_for_changes_override: Some(false),
                ..AssetPlugin::default()
            },
        ))
        .insert_resource(CurrentRegistries::new(registries))
        .insert_resource(Blocks(Arc::clone(&blocks().0)));
        plugins(&mut app);
        app.finish();
        assert!(app.should_exit().is_none());
        app
    }

    #[test]
    fn only_a_dimension_with_structures_places_those_of_an_extra_pack() {
        let app = void_world(|app| {
            app.add_plugins((
                HeightmapPredicatesPlugin,
                NoiseWorldgenPlugin::default(),
                StructuresPlugin,
            ));
        });
        let world = app.world().resource::<Baked<WorldStructures>>();
        let registries = app.world().resource::<CurrentRegistries>();
        let biomes = fixed_void(registries);
        let tables = |name: &str, structures| {
            world
                .dimension(
                    registries,
                    &StructureSource {
                        dimension: &id(name),
                        biomes: &biomes,
                        structures,
                    },
                )
                .unwrap()
        };
        let placed = tables("minecraft:overworld", StructureGeneration::On);
        assert_eq!(placed.live.len(), 1);
        let live: Vec<_> = placed.live[0]
            .1
            .iter()
            .map(|&structure| placed.frozen.structure(structure).unwrap().id.clone())
            .collect();
        assert_eq!(live, [id("example:camp")]);
        let size = |name| {
            let name = ResourceLocation::read(name).unwrap();
            placed.frozen.sized_template(name).unwrap().1
        };
        assert_eq!(size("example:house"), [7, 5, 8]);
        assert_eq!(size("example:missing"), [0; 3]);
        assert!(
            tables("example:lobby", StructureGeneration::Off)
                .live
                .is_empty()
        );
    }

    #[test]
    fn a_world_without_a_noise_generator_gets_no_structure_tables() {
        let app = void_world(|app| {
            app.add_plugins(StructuresPlugin);
        });
        assert!(!app.world().contains_resource::<Baked<WorldStructures>>());
    }
}
