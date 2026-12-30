use std::collections::BTreeSet;

use bevy_app::{App, AppExit, Plugin};
use bevy_asset::AssetServer;
use bevy_ecs::prelude::{Commands, MessageWriter, Res, ResMut, resource_exists};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_state::prelude::OnEnter;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_engine_dimension::DimensionList;
use mcrs_minecraft_engine_dimensions::DimensionGenerators;
use mcrs_minecraft_engine_world::DimensionBuilders;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_vanilla_worldgen_noise::{
    DimensionPlanSet, DimensionStructures, read_templates,
};
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;
use mcrs_minecraft_worldgen_generator::world_tables::{
    StructureSource, freeze_dimension_structures,
};
use tracing::error;

use crate::saved_monuments::build_monument_world;

#[derive(Clone, Copy, Debug, Default)]
pub struct StructuresPlugin;

impl Plugin for StructuresPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(AppState::Playing),
            freeze_structures
                .before(DimensionPlanSet)
                .run_if(resource_exists::<DimensionStructures>),
        );
        app.world_mut()
            .get_resource_or_init::<DimensionBuilders>()
            .add(build_monument_world);
    }
}

fn freeze_structures(
    mut commands: Commands,
    (generators, list): (Res<DimensionGenerators>, Res<DimensionList>),
    (registries, blocks): (Res<CurrentRegistries>, Res<Blocks>),
    asset_server: Res<AssetServer>,
    mut structures: ResMut<DimensionStructures>,
    mut exit: MessageWriter<AppExit>,
) {
    let sources: Vec<_> = generators
        .iter(&list)
        .filter_map(|(key, entry)| match &entry.generator {
            ChunkGenerator::Noise(generator) => Some(StructureSource {
                dimension: key.location(),
                biomes: &generator.biome_source,
                structures: entry.structures,
            }),
            _ => None,
        })
        .collect();
    let templates = |names: &BTreeSet<_>| read_templates(&asset_server, names);
    match freeze_dimension_structures(&registries, &blocks, &sources, &templates) {
        Ok(tables) => structures.0 = tables,
        Err(error) => {
            error!("{error}");
            commands.remove_resource::<DimensionStructures>();
            exit.write(AppExit::error());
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
    use bevy_state::app::{AppExtStates, StatesPlugin};
    use mcrs_minecraft_assets::packs::{PackLayering, layered_reader};
    use mcrs_minecraft_biome::source::BiomeSource;
    use mcrs_minecraft_client_jar::installed_vanilla;
    use mcrs_minecraft_datapack::{DirectoryEntry, DirectoryPacks, PackSource, ReadError};
    use mcrs_minecraft_registries::{Registries, Resolver};
    use mcrs_minecraft_registry_fixtures::{blocks, load_registries};
    use mcrs_minecraft_registry_load::RegistryAdditions;
    use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocation, ResourceLocationBuf};
    use mcrs_minecraft_world_preset::chunk_generator::NoiseChunkGenerator;
    use mcrs_minecraft_world_preset::dimension::{DimensionEntry, StructureGeneration};
    use mcrs_minecraft_worldgen_builtin::add_vanilla_worldgen;
    use mcrs_minecraft_worldgen_fixtures::template;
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

    fn entry(registries: &Registries, structures: StructureGeneration) -> DimensionEntry {
        DimensionEntry {
            dimension_type: registries
                .id(&"minecraft:overworld".parse().unwrap())
                .unwrap(),
            generator: ChunkGenerator::Noise(NoiseChunkGenerator {
                biome_source: BiomeSource::Fixed {
                    biome: registries
                        .id(&"minecraft:the_void".parse().unwrap())
                        .unwrap(),
                },
                settings: registries
                    .id(&"minecraft:overworld".parse().unwrap())
                    .unwrap(),
            }),
            structures,
        }
    }

    fn void_dimensions(
        dimensions: &[(&str, StructureGeneration)],
        prepare: impl FnOnce(&mut App),
    ) -> App {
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
        let entries: Vec<_> = dimensions
            .iter()
            .map(|&(name, structures)| (name.parse().unwrap(), entry(&registries, structures)))
            .collect();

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
            AssetPlugin::default(),
            StatesPlugin,
            StructuresPlugin,
        ))
        .insert_state(AppState::Playing)
        .insert_resource(CurrentRegistries::new(registries))
        .insert_resource(Blocks(Arc::clone(&blocks().0)))
        .insert_resource(DimensionList::new(
            entries
                .iter()
                .map(|(key, entry)| (ResourceKeyBuf::clone(key), entry.dimension_type)),
        ))
        .insert_resource(DimensionGenerators(
            entries.into_iter().map(|(_, entry)| entry).collect(),
        ));
        prepare(&mut app);
        app.update();
        assert!(app.should_exit().is_none());
        app
    }

    #[test]
    fn only_a_dimension_with_structures_places_those_of_an_extra_pack() {
        let app = void_dimensions(
            &[
                ("minecraft:overworld", StructureGeneration::On),
                ("example:lobby", StructureGeneration::Off),
            ],
            |app| {
                app.init_resource::<DimensionStructures>();
            },
        );
        let tables = &app.world().resource::<DimensionStructures>().0;
        let placed = &tables[&id("minecraft:overworld")];
        assert_eq!(placed.live.len(), 1);
        assert_eq!(placed.frozen.templates.len(), 2);
        let size = |name| {
            let name = ResourceLocation::read(name).unwrap();
            placed.frozen.sized_template(name).unwrap().1
        };
        assert_eq!(size("example:house"), [7, 5, 8]);
        assert_eq!(size("example:missing"), [0; 3]);
        assert!(tables[&id("example:lobby")].live.is_empty());
    }

    #[test]
    fn a_world_without_a_noise_generator_gets_no_structure_tables() {
        let app = void_dimensions(&[("minecraft:overworld", StructureGeneration::On)], |_| ());
        assert!(!app.world().contains_resource::<DimensionStructures>());
    }
}
