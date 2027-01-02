use std::path::Path;

use bevy_app::{App, Plugin, TaskPoolPlugin};
use bevy_asset::io::memory::{Dir, MemoryAssetReader};
use bevy_asset::io::{AssetReaderError, AssetSourceBuilder, AssetSourceId};
use bevy_asset::{AssetApp, AssetPlugin, AssetServer};
use mcrs_minecraft_assets::asset::read_whole;
use mcrs_minecraft_assets::packs::{PackLayers, layered_file_source, layered_reader};
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_datapack::VANILLA_PACK;
use mcrs_minecraft_engine_registries::SelectedPacks;
use mcrs_minecraft_noise::proto::NoiseParam;
use mcrs_minecraft_registries::{
    ClientPacks, CurrentRegistries, Declaration, NetworkSnapshot, Registries,
};
use mcrs_minecraft_registry_fixtures::{
    every_registry, from_pack, key_of, loaded_names, tag_members, test_known_packs, test_network,
    test_registries,
};
use mcrs_minecraft_registry_load::{RegistryAdditions, insert_entry};
use mcrs_minecraft_resource::{Registered, RegistryKey, RegistryValue, ResourceLocationBuf, rl};
use mcrs_minecraft_worldgen_carver::config::CarverConfig;
use mcrs_minecraft_worldgen_density_function::DensityFunctionHolder;
use mcrs_minecraft_worldgen_density_function::NoiseGeneratorSettings;
use mcrs_minecraft_worldgen_feature::pool::TemplatePool;
use mcrs_minecraft_worldgen_feature::proto::{Feature, PlacedFeature, ProcessorList};
use mcrs_minecraft_worldgen_structure::{Structure, StructureSet};

use crate::common::{pack_layering, pack_roots, plugin_app};

#[test]
fn the_fallback_serves_only_structure_templates() {
    let set = test_registries();
    let fallback = layered_reader(
        Box::new(MemoryAssetReader {
            root: Dir::default(),
        }),
        &pack_layering(),
    );

    let mut json_paths = 0;
    let built: [(ResourceLocationBuf, Vec<ResourceLocationBuf>); 5] = [
        (
            key_of::<BiomeFile>(),
            from_pack::<BiomeFile>(set, VANILLA_PACK),
        ),
        (
            key_of::<DensityFunctionHolder>(),
            from_pack::<DensityFunctionHolder>(set, VANILLA_PACK),
        ),
        (
            key_of::<NoiseParam>(),
            from_pack::<NoiseParam>(set, VANILLA_PACK),
        ),
        (
            key_of::<NoiseGeneratorSettings>(),
            from_pack::<NoiseGeneratorSettings>(set, VANILLA_PACK),
        ),
        (
            key_of::<TemplatePool>(),
            from_pack::<TemplatePool>(set, VANILLA_PACK),
        ),
    ];
    for (registry, names) in &built {
        for name in names {
            let path = format!(
                "{}/{}/{}.json",
                name.namespace(),
                registry.path(),
                name.path()
            );
            assert!(
                mcrs_minecraft_worldgen_builtin::asset(&path).is_none(),
                "{path} is answered from built-in code"
            );
            assert!(
                matches!(
                    bevy_tasks::block_on(read_whole(&*fallback, Path::new(&path))),
                    Err(AssetReaderError::NotFound(_))
                ),
                "{path} is read through the fallback"
            );
            json_paths += 1;
        }
    }
    assert_eq!(json_paths, 68 + 65 + 55 + 7 + 245);

    let template = mcrs_minecraft_worldgen_builtin::template_paths("minecraft/structure")
        .into_iter()
        .next()
        .expect("the code builds structure templates");
    let bytes = bevy_tasks::block_on(read_whole(&*fallback, Path::new(&template)))
        .unwrap_or_else(|error| panic!("{template}: {error}"));
    assert!(!bytes.is_empty());

    let pattern =
        |name: &str| format!(r#"{{"asset_id":"minecraft:{name}","translation_key":"k"}}"#);
    let root = Dir::default();
    root.insert_asset_text(Path::new("minecraft/banner_pattern/a.json"), &pattern("a"));
    root.insert_asset_text(Path::new("mcrs/datapacks/extra/pack.mcmeta"), "{}");
    root.insert_asset_text(
        Path::new("mcrs/datapacks/extra/minecraft/banner_pattern/b.json"),
        &pattern("b"),
    );
    let mut app = App::new();
    app.register_asset_source(
        AssetSourceId::Default,
        AssetSourceBuilder::new(move || {
            Box::new(PackLayers::new(Box::new(MemoryAssetReader {
                root: root.clone(),
            })))
        }),
    );
    app.add_plugins((
        TaskPoolPlugin::default(),
        AssetPlugin {
            watch_for_changes_override: Some(false),
            ..AssetPlugin::default()
        },
    ));
    let asset_server = app.world().resource::<AssetServer>().clone();
    let source = asset_server.get_source(AssetSourceId::Default).unwrap();
    let bytes = bevy_tasks::block_on(read_whole(
        source.reader(),
        Path::new("minecraft/banner_pattern/b.json"),
    ))
    .expect("the layered reader reads the pack's file at its virtual path");
    assert_eq!(bytes, pattern("b").as_bytes());
}

#[test]
fn the_plugin_and_the_directory_reader_load_equal_sets() {
    let app = plugin_app(());
    let through_plugin: &Registries = app.world().resource::<CurrentRegistries>();
    let through_directory: &Registries = test_registries();

    let registries = every_registry();
    assert!(registries.len() > 100, "the corpus loads few registries");
    for registry in &registries {
        assert_eq!(
            loaded_names(through_plugin, registry),
            loaded_names(through_directory, registry),
            "{registry}"
        );
    }
    let through_plugin_sent = NetworkSnapshot::new(through_plugin).unwrap();
    let sent = |network: &NetworkSnapshot| -> Vec<Vec<u8>> {
        network
            .registry_data(ClientPacks::Unknown)
            .map(|(_, body)| body.to_vec())
            .collect()
    };
    assert_eq!(sent(&through_plugin_sent), sent(test_network()));
    assert_eq!(through_plugin_sent.tags(), test_network().tags());
    assert_eq!(
        app.world().resource::<SelectedPacks>().known,
        test_known_packs()
    );
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct Kit {
    size: i32,
}

impl Registered for Kit {
    const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!("t:kit"));
}

impl RegistryValue for Kit {
    type Registry = Kit;
}

mcrs_minecraft_registries::resolve_as_is!(Kit);

struct KitPlugin;

impl Plugin for KitPlugin {
    fn build(&self, app: &mut App) {
        let mut additions = app.world_mut().get_resource_or_init::<RegistryAdditions>();
        let additions = &mut *additions;
        let files = &mut additions.files;
        files.insert("kit", "data/t/kit/a.json", r#"{"size":1}"#);
        insert_entry::<Kit>(files, "kit", &rl!("t:b").into(), Kit { size: 2 });
        files.insert(
            "kit",
            "data/t/tags/kit/all.json",
            r#"{"values":["t:a","t:b"]}"#,
        );
        additions.embedded_packs.push("kit".to_owned());
        additions
            .declarations
            .push(Declaration::data::<Kit>().synced().into());
    }
}

#[test]
fn plugin_registry_loads_from_embedded_pack_client_view_unchanged() {
    let app = plugin_app(KitPlugin);
    let loaded: &Registries = app.world().resource::<CurrentRegistries>();

    let kits = loaded.registry::<Kit>().expect("the plugin declares t:kit");
    assert_eq!(**kits.values(), [Kit { size: 1 }, Kit { size: 2 }]);
    assert_eq!(loaded_names(loaded, "t:kit"), ["t:a", "t:b"]);
    assert_eq!(tag_members::<Kit>(loaded, "t:all"), ["t:a", "t:b"]);
    for registry in every_registry() {
        assert_eq!(
            loaded_names(loaded, &registry),
            loaded_names(test_registries(), &registry),
            "{registry}"
        );
    }

    let sent = NetworkSnapshot::new(loaded).unwrap();
    for packs in [ClientPacks::Unknown, ClientPacks::Known] {
        assert!(
            (sent.registry_data(packs)).eq(test_network().registry_data(packs)),
            "registry data, packs: {packs:?}"
        );
    }
    assert_eq!(sent.tags(), test_network().tags());
}

fn layered_asset_app() -> App {
    let mut app = App::new();
    app.register_asset_source(
        AssetSourceId::Default,
        layered_file_source(&pack_roots(), &pack_layering()),
    );
    app.add_plugins((
        TaskPoolPlugin::default(),
        AssetPlugin {
            watch_for_changes_override: Some(false),
            ..AssetPlugin::default()
        },
    ));
    app
}

fn built_in_files_read_through_the_layered_file_source(count: usize) {
    let app = layered_asset_app();
    let source = app
        .world()
        .resource::<AssetServer>()
        .get_source(AssetSourceId::Default)
        .expect("default AssetSource missing")
        .reader();

    let paths = mcrs_minecraft_worldgen_builtin::template_paths("minecraft/structure");
    assert!(!paths.is_empty());
    for path in paths.into_iter().take(count) {
        bevy_tasks::block_on(read_whole(source, Path::new(&path)))
            .unwrap_or_else(|error| panic!("{path}: {error}"));
    }
}

#[test]
fn a_built_in_file_reads_through_the_layered_file_source() {
    built_in_files_read_through_the_layered_file_source(1);
}

pub fn worldgen_registries_are_parsed_by_the_loader_not_requested_as_assets(app: &App) {
    fn parsed<R: RegistryValue + 'static>(
        set: &Registries,
    ) -> (ResourceLocationBuf, Vec<ResourceLocationBuf>) {
        let registry = set.registry::<R>().unwrap_or_else(|| {
            panic!("{} is not parsed by the loader", std::any::type_name::<R>())
        });
        let names = registry.iter().map(|(_, name, _)| name.clone()).collect();
        (registry.key().into(), names)
    }

    let set: &Registries = app.world().resource::<CurrentRegistries>();
    let server = app.world().resource::<AssetServer>();

    let counts = [
        (parsed::<CarverConfig>(set), 5),
        (parsed::<Feature>(set), 262),
        (parsed::<PlacedFeature>(set), 300),
        (parsed::<ProcessorList>(set), 40),
        (parsed::<Structure>(set), 52),
        (parsed::<StructureSet>(set), 21),
    ];
    for ((registry, names), expected) in counts {
        assert_eq!(names.len(), expected, "{registry}");
        for name in names {
            let path = format!(
                "{}/{}/{}.json",
                name.namespace(),
                registry.path(),
                name.path()
            );
            assert!(
                server.get_path_ids(path.clone()).is_empty(),
                "{path} was requested as an asset"
            );
        }
    }

    let carvers = set.registry::<CarverConfig>().unwrap();
    assert!(
        carvers
            .by_name(&ResourceLocationBuf::read("minecraft:beta_cave").unwrap())
            .is_some()
    );
}
