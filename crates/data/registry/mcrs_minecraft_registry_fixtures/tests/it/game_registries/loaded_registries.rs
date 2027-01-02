use mcrs_minecraft_biome_file::BiomeFile;
use std::collections::{BTreeMap, BTreeSet};

use mcrs_minecraft_biome::source::{BiomeSource, MultiNoiseBiomeSource};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_client_jar::{installed_vanilla, vanilla_files};
use mcrs_minecraft_datapack::{Level, VANILLA_PACK};
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_environment_key::registry_keys::Timeline;
use mcrs_minecraft_environment_key::registry_keys::WorldClock;
use mcrs_minecraft_game_registries::banner_pattern::BannerPattern;
use mcrs_minecraft_game_registries::chat_type::ChatType;
use mcrs_minecraft_game_registries::registries::Reports;
use mcrs_minecraft_game_registries::registries::reported_names;
use mcrs_minecraft_game_registries::sulfur_cube_archetype::SulfurCubeArchetype;
use mcrs_minecraft_instrument::InstrumentValue;
use mcrs_minecraft_item::PaintingVariantValue;
use mcrs_minecraft_item::dialog::ResolvedDialog;
use mcrs_minecraft_item_shape_codec::{Action, DialogBody, Input};
use mcrs_minecraft_nbt::{Tag, TagRef};
use mcrs_minecraft_registries::{
    ClientPacks, Declaration, Diagnostic, IdSet, Named, Registries, Stage,
};
use mcrs_minecraft_registry_fixtures::{
    every_registry, key_of, load_registries, sent_by, test_registries,
};
use mcrs_minecraft_registry_load::{RegistryAdditions, RegistryLoadError};
use mcrs_minecraft_resource::{Registered, ResourceLocationBuf, TagKeyBuf, rl};
use mcrs_minecraft_resource_id::{Id, TagId};
use mcrs_minecraft_resource_id::{Resolve, Resolver};
use mcrs_minecraft_trim::{TrimMaterial, TrimPattern};
use mcrs_minecraft_world_preset::chunk_generator::ChunkGenerator;
use mcrs_minecraft_world_preset::world_preset::WorldPreset;
use mcrs_minecraft_worldgen_fixtures::vanilla_file;

use crate::common::{WithFiles, assets, datapack_report, loaded_names, read_named, write_named};
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_worldgen_feature::proto::{Feature, PlacedFeature};

#[derive(serde::Deserialize)]
struct ReportedRegistry {
    entries: BTreeMap<String, ReportedEntry>,
}

#[derive(serde::Deserialize)]
struct ReportedEntry {
    protocol_id: usize,
}

fn the_loaded_static_registries_number_their_entries_as_the_report() {
    let report: BTreeMap<String, ReportedRegistry> = serde_json::from_slice(
        &std::fs::read(assets().unwrap().join("mcrs/reports/registries.json")).unwrap(),
    )
    .unwrap();
    assert!(!report.is_empty());
    for (registry, reported) in report {
        let mut expected = vec![String::new(); reported.entries.len()];
        for (name, entry) in reported.entries {
            expected[entry.protocol_id] = name;
        }
        assert_eq!(
            loaded_names(test_registries(), &registry),
            expected,
            "{registry}"
        );
    }
}

fn load_text(files: &[(&str, &str)]) -> String {
    WithFiles::test_pack(files)
        .load()
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default()
}

fn errors_of<T>(loaded: Result<T, RegistryLoadError>) -> Vec<Diagnostic> {
    match loaded {
        Ok(_) => Vec::new(),
        Err(RegistryLoadError::Load(diagnostics)) => diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.level() == Level::Error)
            .cloned()
            .collect(),
        Err(error) => panic!("the load stops before the loader runs: {error}"),
    }
}

fn refused_each(cases: &[(&str, String)]) -> Vec<(String, String)> {
    let names: Vec<String> = (0..cases.len()).map(|at| format!("odd{at:03}")).collect();
    let paths: Vec<String> = cases
        .iter()
        .zip(&names)
        .map(|((registry, _), name)| format!("minecraft/{registry}/{name}.json"))
        .collect();
    let files: Vec<(&str, &str)> = paths
        .iter()
        .zip(cases)
        .map(|(path, (_, json))| (path.as_str(), json.as_str()))
        .collect();
    let diagnostics: Vec<String> = errors_of(WithFiles::test_pack(&files).load())
        .iter()
        .map(ToString::to_string)
        .collect();
    names
        .into_iter()
        .map(|name| {
            let entry = format!("minecraft:{name}");
            let text = diagnostics
                .iter()
                .filter(|text| text.contains(&entry))
                .cloned()
                .collect::<Vec<_>>()
                .join("\n");
            (name, text)
        })
        .collect()
}

fn instrument(sound: &str) -> String {
    format!(
        r#"{{"sound_event":"{sound}","use_duration":7.0,"range":256.0,
        "description":{{"translate":"instrument.minecraft.ponder_goat_horn"}}}}"#
    )
}

fn every_registry_of_the_reports_is_loaded() {
    let report = datapack_report();
    let set = test_registries();
    for registry in every_registry() {
        assert!(
            set.names_of(&ResourceLocationBuf::read(&registry).unwrap())
                .is_some(),
            "{registry} is not loaded"
        );
    }
    let vanilla = installed_vanilla().unwrap();
    for (registry, flags) in &report.registries {
        let directory = registry.trim_start_matches("minecraft:");
        if vanilla.list(directory).is_ok() {
            assert!(
                flags.elements,
                "{registry} has files in the vanilla data pack and no elements"
            );
        }
    }
}

#[test]
fn the_vanilla_pack_loads_without_world_generation_and_names_its_registries_only() {
    let source = WithFiles::over_assets().hiding("mcrs/datapacks/beta");
    let (registries, _) = load_registries(&source, RegistryAdditions::default())
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(registries.registry::<BiomeFile>().is_some());
    assert!(registries.registry::<Feature>().is_none());
    let placed = registries
        .names_of(&key_of::<PlacedFeature>())
        .expect("the placed features are declared by their names");
    assert!(!placed.is_empty());
    assert!(
        registries
            .names_of(rl!("minecraft:worldgen/feature_type"))
            .is_none()
    );
}

#[test]
fn a_biome_placing_a_feature_outside_the_allowed_range_fails_the_load() {
    let in_square = r#"{"type":"minecraft:in_square"}"#;
    let swing = r#"{"type":"minecraft:uniform","min_inclusive":-16,"max_inclusive":16}"#;
    let placed = |placement: String| {
        format!(r#"{{"feature":"minecraft:test_feature","placement":[{placement}]}}"#)
    };
    let far = placed(format!("{in_square},{in_square},{in_square}"));
    let edge = placed(format!(
        r#"{in_square},{{"type":"minecraft:offset","x":{swing},"y":0,"z":{swing}}}"#
    ));
    let biome = r##"{"temperature":0.5,"downfall":0.5,"has_precipitation":true,"effects":{"water_color":"#3f76e4"},
        "features":[["minecraft:test_far","minecraft:test_edge"]]}"##;
    let refused = load_text(&[
        (
            "minecraft/worldgen/feature/test_feature.json",
            r#"{"type":"minecraft:no_op","config":{}}"#,
        ),
        ("minecraft/worldgen/placed_feature/test_far.json", &far),
        ("minecraft/worldgen/placed_feature/test_edge.json", &edge),
        ("minecraft/worldgen/biome/test_biome.json", biome),
    ]);
    let line = refused
        .lines()
        .find(|line| line.contains("test_biome"))
        .unwrap_or_else(|| panic!("no line names the biome: {refused}"));
    assert!(
        line.contains("cover too large domain in XZ plane, must be at most [-16, 31]"),
        "{line}"
    );
    assert!(
        line.contains("test_far (features[0][0]) has [0, 45]"),
        "{line}"
    );
    assert!(!line.contains("test_edge"), "{line}");
}

#[test]
fn embedded_pack_overrides_vanilla_below_root_packs_and_is_sent() {
    let pattern =
        |name: &str| format!(r#"{{"asset_id":"minecraft:{name}","translation_key":"k"}}"#);
    let source = WithFiles::over_assets()
        .pack("mcrs/datapacks/zz_world")
        .with(
            "mcrs/datapacks/zz_world/minecraft/banner_pattern/piglin.json",
            pattern("world"),
        );
    let embedding = |ids: &[&str]| {
        let mut additions = source.additions();
        for name in ["globe", "piglin"] {
            let path = format!("data/minecraft/banner_pattern/{name}.json");
            additions.files.insert("extra", path, pattern("embedded"));
        }
        additions.embedded_packs = ids.iter().map(std::string::ToString::to_string).collect();
        additions
    };

    let (registries, _) =
        load_registries(&source, embedding(&["extra"])).unwrap_or_else(|error| panic!("{error}"));
    let patterns = registries.registry::<BannerPattern>().unwrap();
    let entry = |name: &str| {
        let id = patterns
            .by_name(&ResourceLocationBuf::read(name).unwrap())
            .unwrap();
        let origin = registries.origin(id).unwrap();
        let asset = patterns.get(id).unwrap().asset_id.to_string();
        (origin.id(), origin.known(), asset)
    };
    assert_eq!(
        entry("minecraft:creeper"),
        (VANILLA_PACK, true, "minecraft:creeper".to_owned())
    );
    assert_eq!(
        entry("minecraft:globe"),
        ("extra", false, "minecraft:embedded".to_owned())
    );
    assert_eq!(
        entry("minecraft:piglin"),
        ("file/zz_world", false, "minecraft:world".to_owned())
    );
    let (_, sent) = (sent_by(&registries, ClientPacks::Known)
        .registries
        .into_iter())
    .find(|(registry, _)| registry.as_str() == "minecraft:banner_pattern")
    .expect("the banner patterns are synced");
    let with_data = |name: &str| {
        (sent.iter())
            .find(|(entry, _)| entry.as_str() == name)
            .map(|(_, data)| data.is_some())
    };
    assert_eq!(with_data("minecraft:creeper"), Some(false));
    assert_eq!(with_data("minecraft:globe"), Some(true));

    for ids in [&["extra", "extra"][..], &["file/zz_world"], &[VANILLA_PACK]] {
        match load_registries(&source, embedding(ids)) {
            Err(error @ RegistryLoadError::Pack(_)) => {
                let message = core::error::Error::source(&error)
                    .map(ToString::to_string)
                    .unwrap_or_default();
                assert!(message.contains(ids.last().unwrap()), "{ids:?}: {message}");
            }
            Ok(_) => panic!("{ids:?}: the load succeeds"),
            Err(error) => panic!("{ids:?}: {error}"),
        }
    }
}

#[test]
fn an_unreadable_registry_file_is_a_report_entry_naming_its_path() {
    let refused = WithFiles::over_assets()
        .pack("mcrs/datapacks/broken")
        .unreadable("mcrs/datapacks/broken/minecraft/worldgen/biome/ghost.json")
        .load()
        .err();

    let refused = refused.expect("a file that does not read is refused");
    let message = core::error::Error::source(&refused)
        .map(ToString::to_string)
        .unwrap_or_default();
    assert!(
        message.contains("broken/minecraft/worldgen/biome/ghost.json"),
        "{message}"
    );
}

#[test]
fn an_extra_declaration_takes_the_stage_the_report_gives_its_key_or_keeps_its_own() {
    let reports = Reports {
        datapack: include_bytes!("../../../../../../../assets/mcrs/reports/datapack.json"),
        registries: include_bytes!("../../../../../../../assets/mcrs/reports/registries.json"),
    };
    let declarations = mcrs_minecraft_game_registries::registries::declarations(
        reports,
        vec![
            Declaration::names_only(rl!("minecraft:trade_set").into(), Stage::Reloadable),
            Declaration::names_only(rl!("test:extra").into(), Stage::Reloadable),
        ],
    )
    .unwrap_or_else(|error| panic!("{error}"));

    let stages = |key: &str| -> Vec<Stage> {
        let key = ResourceLocationBuf::read(key).unwrap();
        let declared = declarations
            .iter()
            .filter(|declaration| *declaration.key() == key);
        declared.map(Declaration::stage).collect()
    };
    assert_eq!(stages("minecraft:trade_set"), [Stage::World]);
    assert_eq!(stages("test:extra"), [Stage::Reloadable]);
}

#[test]
fn reported_names_follow_the_protocol_ids_and_a_bad_report_is_refused() {
    let registry = rl!("test:sound");
    let names = reported_names(
        br#"{"test:sound":{"entries":{"test:a":{"protocol_id":1},"test:b":{"protocol_id":0}}}}"#,
        registry,
    )
    .unwrap();
    assert_eq!(names, [rl!("test:b").to_buf(), rl!("test:a").to_buf()]);

    for (report, expected) in [
        (r#"{"test:other":{"entries":{}}}"#, "test:sound"),
        (
            r#"{"test:sound":{"entries":{"test:a":{"protocol_id":0},"test:b":{"protocol_id":2}}}}"#,
            "test:b: the protocol id 2",
        ),
        (
            r#"{"test:sound":{"entries":{"test:a":{"protocol_id":0},"test:b":{"protocol_id":0}}}}"#,
            "test:b: the protocol id 0",
        ),
        (
            r#"{"test:sound":{"entries":{"Not A Name":{"protocol_id":0}}}}"#,
            "Not A Name",
        ),
    ] {
        let error = reported_names(report.as_bytes(), registry).unwrap_err();
        assert!(error.to_string().contains(expected), "{report}: {error}");
    }
}

#[test]
fn an_unknown_field_of_a_synced_value_is_ignored() {
    fn ignores<T: Resolve<Named: serde::de::DeserializeOwned + serde::Serialize>>(
        plain: &str,
        extended: &str,
    ) {
        assert_eq!(
            round_trip_named::<T>(extended),
            round_trip_named::<T>(plain)
        );
    }
    ignores::<InstrumentValue>(
        r#"{"sound_event":"minecraft:item.goat_horn.sound.0","use_duration":7.0,"range":256.0,
            "description":"d"}"#,
        r#"{"sound_event":"minecraft:item.goat_horn.sound.0","use_duration":7.0,"range":256.0,
            "description":"d","volume":1.0}"#,
    );
    ignores::<ResolvedDialog>(
        r#"{"type":"minecraft:notice","title":"t",
            "inputs":[{"key":"k","label":"L","type":"minecraft:boolean"}],
            "action":{"label":"x","action":{"type":"minecraft:run_command","command":"x"}}}"#,
        r#"{"type":"minecraft:notice","title":"t","bogus":1,
            "inputs":[{"key":"k","label":"L","type":"minecraft:boolean","bogus":1}],
            "action":{"label":"x","bogus":1,
                "action":{"type":"minecraft:run_command","command":"x","bogus":1}}}"#,
    );
    ignores::<ChatType>(
        r#"{"chat":{"translation_key":"k","parameters":[],"style":{"color":"gray"}},
            "narration":{"translation_key":"k","parameters":[]}}"#,
        r#"{"chat":{"translation_key":"k","parameters":[],"style":{"color":"gray","bogus":1}},
            "narration":{"translation_key":"k","parameters":[],"bogus":1},"bogus":1}"#,
    );
}

#[test]
fn a_painting_the_game_refuses_fails_to_parse() {
    let set = test_registries();
    let painting =
        |width: u32| format!(r#"{{"asset_id": "minecraft:kebab", "width": {width}, "height": 1}}"#);
    assert!(read_named::<PaintingVariantValue>(set, &painting(16)).is_ok());
    assert!(read_named::<PaintingVariantValue>(set, &painting(17)).is_err());
}

#[test]
fn a_file_the_game_refuses_names_its_registry_entry_and_file() {
    let cases: [(&str, String, &[&str]); 5] = [
        ("instrument", "{}".to_owned(), &["sound_event"]),
        (
            "instrument",
            instrument("minecraft:stick"),
            &["minecraft:sound_event", "minecraft:stick"],
        ),
        (
            "damage_type",
            r#"{"message_id":"x","scaling":"sometimes","exhaustion":0.0}"#.to_owned(),
            &["sometimes", "when_caused_by_living_non_player"],
        ),
        (
            "enchantment",
            enchantment_json(r##""#minecraft:nowhere""##, ""),
            &["minecraft:item", "minecraft:nowhere"],
        ),
        (
            "sulfur_cube_archetype",
            archetype_json("minecraft:no_such_attribute"),
            &["minecraft:attribute", "minecraft:no_such_attribute"],
        ),
    ];
    let refused = refused_each(
        &cases
            .iter()
            .map(|(registry, json, _)| (*registry, json.clone()))
            .collect::<Vec<_>>(),
    );
    for ((registry, json, parts), (name, text)) in cases.iter().zip(refused) {
        let entry = [
            format!("minecraft:{registry}"),
            format!("minecraft/{registry}/{name}.json"),
        ];
        for part in entry
            .iter()
            .map(String::as_str)
            .chain(parts.iter().copied())
        {
            assert!(text.contains(part), "{part} missing for {json}:\n{text}");
        }
    }
}

const VARIANT_REGISTRIES: [&str; 13] = [
    "minecraft:wolf_variant",
    "minecraft:wolf_sound_variant",
    "minecraft:pig_variant",
    "minecraft:pig_sound_variant",
    "minecraft:cow_variant",
    "minecraft:cow_sound_variant",
    "minecraft:chicken_variant",
    "minecraft:chicken_sound_variant",
    "minecraft:cat_variant",
    "minecraft:cat_sound_variant",
    "minecraft:frog_variant",
    "minecraft:zombie_nautilus_variant",
    "minecraft:painting_variant",
];

#[test]
fn an_empty_variant_registry_fails_the_load() {
    let without_variants =
        VARIANT_REGISTRIES
            .iter()
            .fold(WithFiles::over_assets(), |source, registry| {
                let path = registry.trim_start_matches("minecraft:");
                source
                    .hiding(&format!("minecraft/{path}"))
                    .hiding(&format!("minecraft/tags/{path}"))
            });
    let errors = errors_of(without_variants.load());
    for registry in VARIANT_REGISTRIES {
        assert!(
            errors.iter().any(|error| matches!(
                error,
                Diagnostic::EmptyRegistry { registry: empty } if empty.as_str() == registry
            )),
            "{registry} is not refused as empty: {errors:?}"
        );
    }
}

fn registered_names(registry: &str) -> BTreeSet<String> {
    loaded_names(test_registries(), registry)
        .into_iter()
        .collect()
}

fn round_trip_named<T: Resolve>(json: &str) -> serde_json::Value
where
    T::Named: serde::de::DeserializeOwned + serde::Serialize,
{
    let value: T = read_named(test_registries(), json).unwrap_or_else(|e| panic!("{json}: {e}"));
    let text = serde_json::to_string(&write_named(test_registries(), &value)).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn round_trip_read<T: serde::de::DeserializeOwned + serde::Serialize>(
    json: &str,
) -> serde_json::Value {
    let value: T = serde_json::from_str(json).unwrap_or_else(|e| panic!("{json}: {e}"));
    let text = serde_json::to_string(&value).unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn every_vanilla_instrument_and_trim_file_writes_back_as_read() {
    let registries: [(&str, fn(&str) -> serde_json::Value); 3] = [
        ("instrument", round_trip_read::<InstrumentValue<Named>>),
        ("trim_material", round_trip_read::<TrimMaterial<Named>>),
        ("trim_pattern", round_trip_read::<TrimPattern<Named>>),
    ];
    for (registry, round_trip) in registries {
        let paths = vanilla_files(registry, ".json").unwrap();
        assert!(!paths.is_empty(), "{registry}");
        for path in paths {
            let text = String::from_utf8(vanilla_file(&path)).unwrap();
            let read: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert_eq!(round_trip(&text), read, "{path}");
        }
    }
}

fn assert_samples_round_trip(
    type_registry: &str,
    round_trip: fn(&str) -> serde_json::Value,
    samples: &[(&str, &str)],
) {
    let sampled: BTreeSet<String> = samples.iter().map(|(name, _)| (*name).to_owned()).collect();
    assert_eq!(
        sampled,
        registered_names(type_registry),
        "a sample for each type {type_registry} registers, and no other"
    );
    for (name, json) in samples {
        let written = round_trip(json);
        let read: serde_json::Value = serde_json::from_str(json).unwrap();
        assert_eq!(written, read, "{name}");
        assert_eq!(written["type"], *name, "{json}");
    }
}

fn synced_named<T: Resolve>(json: &str) -> mcrs_minecraft_nbt::Compound
where
    T::Named: serde::de::DeserializeOwned + serde::Serialize,
{
    let value: T = read_named(test_registries(), json).unwrap_or_else(|e| panic!("{json}: {e}"));
    mcrs_minecraft_nbt_serde::to_nbt_compound(&write_named(test_registries(), &value)).unwrap()
}

const DIALOG_SAMPLES: &[(&str, &str)] = &[
    (
        "minecraft:notice",
        r#"{"type":"minecraft:notice","title":{"translate":"t"},"external_title":"outer",
            "can_close_with_escape":false,"pause":false,"after_action":"none",
            "body":[{"type":"minecraft:plain_message","contents":"a"},
                {"type":"minecraft:plain_message","contents":"b","width":300}],
            "inputs":[{"type":"minecraft:text","key":"name","label":"Name"}],
            "action":{"label":"Go","tooltip":"tip","width":100,
                "action":{"type":"minecraft:run_command","command":"say hi"}}}"#,
    ),
    (
        "minecraft:confirmation",
        r#"{"type":"minecraft:confirmation","title":"Sure?",
            "body":{"type":"minecraft:plain_message","contents":"a"},
            "yes":{"label":"Yes"},
            "no":{"label":"No","action":{"type":"minecraft:show_dialog",
                "dialog":"minecraft:server_links"}}}"#,
    ),
    (
        "minecraft:multi_action",
        r#"{"type":"minecraft:multi_action","title":"Pick",
            "actions":[{"label":"A"},
                {"label":"B","action":{"type":"minecraft:change_page","page":2}}],
            "exit_action":{"label":"Back","width":200},"columns":3}"#,
    ),
    (
        "minecraft:server_links",
        r#"{"type":"minecraft:server_links","title":"Links","button_width":310,"columns":1,
            "exit_action":{"label":"Back"}}"#,
    ),
    (
        "minecraft:dialog_list",
        r#"{"type":"minecraft:dialog_list","title":"More",
            "dialogs":["minecraft:server_links","minecraft:custom_options"],
            "columns":1,"button_width":310}"#,
    ),
    (
        "minecraft:dialog_list",
        r#"{"type":"minecraft:dialog_list","title":"Mixed",
            "dialogs":["minecraft:server_links",{"type":"minecraft:notice","title":"inline"}]}"#,
    ),
];

const BODY_SAMPLES: &[(&str, &str)] = &[
    (
        "minecraft:item",
        r#"{"type":"minecraft:item","item":{"id":"minecraft:apple","count":2},
            "description":{"contents":"d","width":100},"show_decorations":false,
            "show_tooltip":false,"width":32,"height":64}"#,
    ),
    (
        "minecraft:plain_message",
        r#"{"type":"minecraft:plain_message","contents":{"translate":"x"},"width":300}"#,
    ),
];

const INPUT_SAMPLES: &[(&str, &str)] = &[
    (
        "minecraft:boolean",
        r#"{"type":"minecraft:boolean","key":"flag","label":"F","initial":true,
            "on_true":"yes","on_false":"no"}"#,
    ),
    (
        "minecraft:number_range",
        r#"{"type":"minecraft:number_range","key":"n","width":300,"label":"N",
            "label_format":"x.y","start":0.0,"end":10.0,"initial":5.0,"step":0.5}"#,
    ),
    (
        "minecraft:single_option",
        r#"{"type":"minecraft:single_option","key":"o","width":100,
            "options":[{"id":"a","display":"A","initial":true},{"id":"b"}],
            "label":"O","label_visible":false}"#,
    ),
    (
        "minecraft:text",
        r#"{"type":"minecraft:text","key":"t","width":100,"label":"T","label_visible":false,
            "initial":"ab","max_length":10,"multiline":{"max_lines":4,"height":64}}"#,
    ),
];

const ACTION_SAMPLES: &[(&str, &str)] = &[
    (
        "minecraft:open_url",
        r#"{"type":"minecraft:open_url","url":"https://example.com"}"#,
    ),
    (
        "minecraft:run_command",
        r#"{"type":"minecraft:run_command","command":"say hi"}"#,
    ),
    (
        "minecraft:suggest_command",
        r#"{"type":"minecraft:suggest_command","command":"say hi"}"#,
    ),
    (
        "minecraft:show_dialog",
        r#"{"type":"minecraft:show_dialog","dialog":"minecraft:server_links"}"#,
    ),
    (
        "minecraft:change_page",
        r#"{"type":"minecraft:change_page","page":2}"#,
    ),
    (
        "minecraft:copy_to_clipboard",
        r#"{"type":"minecraft:copy_to_clipboard","value":"v"}"#,
    ),
    (
        "minecraft:custom",
        r#"{"type":"minecraft:custom","id":"minecraft:ping","payload":{"a":1}}"#,
    ),
    (
        "minecraft:dynamic/run_command",
        r#"{"type":"minecraft:dynamic/run_command","template":"say $(who)"}"#,
    ),
    (
        "minecraft:dynamic/custom",
        r#"{"type":"minecraft:dynamic/custom","id":"minecraft:ping","additions":{"a":"b"}}"#,
    ),
];

fn every_dialog_type_round_trips() {
    assert_samples_round_trip(
        "minecraft:dialog_type",
        round_trip_named::<ResolvedDialog>,
        DIALOG_SAMPLES,
    );
    assert_samples_round_trip(
        "minecraft:dialog_body_type",
        round_trip_read::<DialogBody>,
        BODY_SAMPLES,
    );
    assert_samples_round_trip(
        "minecraft:input_control_type",
        round_trip_read::<Input>,
        INPUT_SAMPLES,
    );
    assert_samples_round_trip(
        "minecraft:dialog_action_type",
        round_trip_read::<Action>,
        ACTION_SAMPLES,
    );

    let read = |json: &str| round_trip_named::<ResolvedDialog>(json);
    assert_eq!(
        read(
            r#"{"type":"minecraft:notice","title":"t",
                "body":{"type":"minecraft:item","item":"minecraft:apple","description":"d"},
                "inputs":[{"type":"minecraft:single_option","key":"o","label":"O",
                    "options":["a","b"]}],
                "action":{"label":"ok","action":{"type":"run_command","command":"x"}}}"#
        ),
        serde_json::json!({
            "type": "minecraft:notice",
            "title": "t",
            "body": {"type": "minecraft:item", "item": {"id": "minecraft:apple"},
                "description": {"contents": "d"}},
            "inputs": [{"type": "minecraft:single_option", "key": "o", "label": "O",
                "options": [{"id": "a"}, {"id": "b"}]}],
            "action": {"label": "ok",
                "action": {"type": "minecraft:run_command", "command": "x"}},
        }),
        "alternative spellings are read as the game reads them and written in its primary form"
    );
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table of out-of-range dialog values, each against the field its error must name"
)]
fn a_dialog_value_outside_its_range_fails() {
    let dialog = |fields: &str| format!(r#"{{"title":"t",{fields}}}"#);
    let notice = |fields: &str| dialog(&format!(r#""type":"minecraft:notice",{fields}"#));
    let input = |control: &str| {
        notice(&format!(
            r#""inputs":[{{"key":"k","label":"L",{control}}}]"#
        ))
    };
    let action = |action: &str| notice(&format!(r#""action":{{"label":"x","action":{action}}}"#));

    let cases = [
        (notice(r#""action":{"label":"x","width":0}"#), "[1;1024]"),
        (notice(r#""action":{"label":"x","width":1025}"#), "[1;1024]"),
        (
            dialog(r#""type":"minecraft:server_links","columns":0"#),
            "positive",
        ),
        (
            dialog(r#""type":"minecraft:server_links","button_width":0"#),
            "[1;1024]",
        ),
        (
            input(r#""type":"minecraft:number_range","start":0.0,"end":1.0,"step":0.0"#),
            "Value must be positive: 0.0",
        ),
        (
            input(r#""type":"minecraft:number_range","start":0.0,"end":1.0,"initial":2.0"#),
            "outside of range",
        ),
        (
            input(r#""type":"minecraft:number_range","start":1e40,"end":1.0"#),
            "Value must be finite: Infinity",
        ),
        (
            notice(r#""inputs":[{"type":"minecraft:boolean","key":"\u00bd","label":"L"}]"#),
            "not a valid input name",
        ),
        (
            action(r#"{"type":"minecraft:dynamic/run_command","template":"say $(\ud835\udc00)"}"#),
            "Invalid macro variable name",
        ),
        (
            input(r#""type":"minecraft:text","max_length":0"#),
            "positive",
        ),
        (
            input(r#""type":"minecraft:text","initial":"abc","max_length":2"#),
            "exceeds allowed size",
        ),
        (
            input(r#""type":"minecraft:single_option","options":[]"#),
            "must have contents",
        ),
        (
            input(
                r#""type":"minecraft:single_option","options":[{"id":"a","initial":true},{"id":"b","initial":true}]"#,
            ),
            "Multiple initial values",
        ),
        (
            notice(r#""inputs":[{"type":"minecraft:boolean","key":"a b","label":"L"}]"#),
            "not a valid input name",
        ),
        (
            dialog(r#""type":"minecraft:multi_action","actions":[]"#),
            "must have contents",
        ),
        (notice(r#""pause":true,"after_action":"none""#), "unpause"),
        (notice(r#""after_action":"later""#), "later"),
        (
            dialog(r#""type":"minecraft:lightning""#),
            "minecraft:lightning",
        ),
        (
            notice(r#""body":{"type":"minecraft:plain_message","contents":"a","width":0}"#),
            "[1;1024]",
        ),
        (
            notice(r#""body":{"type":"minecraft:item","item":"minecraft:apple","width":257}"#),
            "[1;256]",
        ),
        (
            notice(
                r#""body":{"type":"minecraft:item","item":"minecraft:apple","description":{"contents":"d","width":0}}"#,
            ),
            "did not match any variant",
        ),
        (
            notice(
                r#""body":{"type":"minecraft:item","item":{"id":"minecraft:apple","count":1.5}}"#,
            ),
            "expected an integer from",
        ),
        (
            notice(
                r#""body":{"type":"minecraft:item","item":{"id":"minecraft:apple","components":{"minecraft:max_stack_size":16.5}}}"#,
            ),
            "does not match its shape",
        ),
        (
            action(r#"{"type":"minecraft:open_file","path":"x"}"#),
            "open_file",
        ),
        (
            action(r#"{"type":"minecraft:change_page","page":0}"#),
            "positive",
        ),
        (
            action(r#"{"type":"minecraft:dynamic/run_command","template":"no variables"}"#),
            "No variables in macro",
        ),
        (
            action(r#"{"type":"minecraft:dynamic/run_command","template":"say $(who"}"#),
            "Unterminated macro variable",
        ),
    ];
    let refused = refused_each(
        &cases
            .iter()
            .map(|(json, _)| ("dialog", json.clone()))
            .collect::<Vec<_>>(),
    );
    for ((json, part), (name, text)) in cases.iter().zip(refused) {
        assert!(
            text.contains(part),
            "{part} missing for {name} {json}:\n{text}"
        );
    }
}

#[test]
fn dialog_values_are_synced_with_the_tags_the_game_writes() {
    let dialog = synced_named::<ResolvedDialog>(
        r#"{"type":"minecraft:multi_action","title":"Pick",
            "actions":[{"label":"A","width":100,
                "action":{"type":"minecraft:change_page","page":2}}],
            "inputs":[{"type":"minecraft:number_range","key":"n","label":"N",
                "start":0.0,"end":10.0,"step":0.5}],
            "pause":false,"after_action":"none","columns":3}"#,
    );
    for (field, tag) in [
        ("columns", Tag::Int(3)),
        ("pause", Tag::Byte(0)),
        ("after_action", Tag::from("none".to_owned())),
    ] {
        assert_eq!(dialog.get(field), Some(tag.view()), "{field}");
    }
    let TagRef::List(actions) = dialog.get("actions").expect("the actions are a list") else {
        panic!("the actions are not a list");
    };
    let TagRef::Compound(button) = actions.get(0).expect("a button") else {
        panic!("a button is not a compound");
    };
    assert_eq!(button.get("width"), Some(TagRef::Int(100)));
    let TagRef::Compound(click) = button.get("action").expect("the button acts") else {
        panic!("an action is not a compound");
    };
    assert_eq!(click.get("page"), Some(TagRef::Int(2)));
    assert_eq!(
        click.get("type"),
        Some(Tag::from("minecraft:change_page").view())
    );
    let TagRef::List(inputs) = dialog.get("inputs").expect("the inputs are a list") else {
        panic!("the inputs are not a list");
    };
    let TagRef::Compound(range) = inputs.get(0).expect("an input") else {
        panic!("an input is not a compound");
    };
    assert_eq!(range.get("start"), Some(TagRef::Float(0.0)));
    assert_eq!(range.get("step"), Some(TagRef::Float(0.5)));
}

fn enchantment_json(supported_items: &str, effects: &str) -> String {
    format!(
        r#"{{"description":{{"translate":"enchantment.minecraft.odd"}},
        "min_cost":{{"base":1,"per_level_above_first":1}},
        "max_cost":{{"base":2,"per_level_above_first":1}},
        "anvil_cost":1,"slots":["mainhand"],"supported_items":{supported_items},
        "weight":1,"max_level":1{effects}}}"#
    )
}

fn archetype_json(attribute: &str) -> String {
    format!(
        r#"{{"attribute_modifiers":[{{"amount":-1.0,"attribute":"{attribute}",
        "id":"minecraft:odd_add_knockback_resistance","operation":"add_value"}}],
        "items":"minecraft:slime_ball",
        "knockback_modifiers":{{"horizontal_power":0.4,"vertical_power":0.1}},
        "sound_settings":{{"hit_sound":"minecraft:entity.sulfur_cube.regular.hit",
        "push_sound":"minecraft:entity.sulfur_cube.regular.push",
        "push_sound_cooldown":0.5,"push_sound_impulse_threshold":0.2}}}}"#
    )
}

#[test]
fn an_archetype_the_game_refuses_fails_to_parse() {
    let valid: serde_json::Value =
        serde_json::from_str(&archetype_json("minecraft:knockback_resistance")).unwrap();
    assert_eq!(
        round_trip_named::<SulfurCubeArchetype>(&valid.to_string()),
        valid
    );

    let mut full = valid.clone();
    full["buoyant"] = serde_json::json!(true);
    full["explosion"] = serde_json::json!({"power": 3, "causes_fire": false, "fuse": 120});
    full["contact_damage"] = serde_json::json!({
        "damage_type": "minecraft:sulfur_cube_hot",
        "amount": {"type": "minecraft:uniform", "min_inclusive": 0.5, "max_exclusive": 1.5},
        "attribute_to_source": true,
    });
    assert_eq!(
        round_trip_named::<SulfurCubeArchetype>(&full.to_string()),
        full
    );

    let refused = [
        (
            "/explosion",
            serde_json::json!({"power": -1, "causes_fire": false, "fuse": 10}),
            "non-negative",
        ),
        (
            "/explosion",
            serde_json::json!({"power": 1, "causes_fire": false, "fuse": 0}),
            "positive",
        ),
        (
            "/contact_damage",
            serde_json::json!({"damage_type": "minecraft:sulfur_cube_hot", "amount": -1.0,
                "attribute_to_source": false}),
            "too low",
        ),
        (
            "/contact_damage",
            serde_json::json!({"damage_type": "minecraft:no_such_damage", "amount": 1.0,
                "attribute_to_source": false}),
            "minecraft:no_such_damage",
        ),
        (
            "/sound_settings/hit_sound",
            serde_json::json!("minecraft:no_such_sound"),
            "minecraft:no_such_sound",
        ),
        (
            "/attribute_modifiers/0/operation",
            serde_json::json!("multiply"),
            "multiply",
        ),
    ];
    for (pointer, value, expected) in refused {
        let mut json = valid.clone();
        let (parent, key) = pointer.rsplit_once('/').unwrap();
        json.pointer_mut(parent)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert(key.to_owned(), value);
        let message = read_named::<SulfurCubeArchetype>(test_registries(), &json.to_string())
            .expect_err(pointer)
            .to_string();
        assert!(message.contains(expected), "{pointer}: {message}");
    }
}

fn timeline_file(clock: &str, markers: &str) -> String {
    format!(r#"{{"clock":"{clock}","period_ticks":24000,"time_markers":{markers}}}"#)
}

pub(crate) fn load_shipped_and(
    directory: &str,
    files: &[(&str, String)],
) -> Result<Registries, RegistryLoadError> {
    let files: Vec<(String, &str)> = files
        .iter()
        .map(|(name, json)| (format!("{directory}/{name}.json"), json.as_str()))
        .collect();
    WithFiles::test_pack(&files)
        .load()
        .map(|(registries, _)| registries)
}

#[test]
fn a_time_marker_defined_twice_for_one_clock_fails_the_load() {
    let refused = load_shipped_and(
        "test/timeline",
        &[
            (
                "first",
                timeline_file("minecraft:overworld", r#"{"test:marker":1000}"#),
            ),
            (
                "second",
                timeline_file("minecraft:overworld", r#"{"test:marker":2000}"#),
            ),
        ],
    );
    let errors = errors_of(refused);
    let [
        Diagnostic::Entry {
            registry,
            entry,
            message,
            ..
        },
    ] = errors.as_slice()
    else {
        panic!("one entry error expected: {errors:?}");
    };
    assert_eq!(registry.as_str(), "minecraft:timeline");
    assert_eq!(
        entry.as_str(),
        "test:second",
        "the error names the second timeline"
    );
    assert!(message.contains("test:marker"), "{message}");
    assert!(message.contains("minecraft:overworld"), "{message}");
    assert!(message.contains("more than once"), "{message}");
}

fn overworld_dimension_type_with(
    changes: &[(&str, Option<&str>)],
) -> Result<DimensionTypeFile, String> {
    let mut file: serde_json::Value =
        serde_json::from_slice(&vanilla_file("dimension_type/overworld.json")).unwrap();
    for (field, value) in changes {
        match value {
            Some(json) => file[*field] = serde_json::from_str(json).unwrap(),
            None => {
                file.as_object_mut().unwrap().remove(*field);
            }
        }
    }
    read_named(test_registries(), &file.to_string()).map_err(|error| error.to_string())
}

fn tag_in<R: Registered>(set: &Registries, name: &str) -> TagId<R> {
    set.tags::<R>()
        .unwrap_or_else(|| panic!("{} has loaded tags", std::any::type_name::<R>()))
        .id(&TagKeyBuf::from_location(
            ResourceLocationBuf::read(name).unwrap(),
        ))
        .unwrap_or_else(|| panic!("{name} is a loaded tag"))
}

fn id_in<R: Registered>(set: &Registries, name: &str) -> Id<R> {
    set.id(&name.parse().unwrap())
        .unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn a_dimension_type_reads_its_holder_fields_as_vanilla_does() {
    let set = test_registries();
    let stone = Block::Stone.id();
    let overworld_clock = id_in::<WorldClock>(set, "minecraft:overworld");

    let infiniburn: [(&str, IdSet<Block>); 3] = [
        (
            r##""#minecraft:infiniburn_overworld""##,
            IdSet::Tag(tag_in::<Block>(set, "minecraft:infiniburn_overworld")),
        ),
        (r#""minecraft:stone""#, IdSet::List(Box::new([stone]))),
        (r#"["minecraft:stone"]"#, IdSet::List(Box::new([stone]))),
    ];
    for (json, expected) in infiniburn {
        let read = overworld_dimension_type_with(&[("infiniburn", Some(json))])
            .unwrap_or_else(|e| panic!("{json}: {e}"));
        assert_eq!(read.infiniburn, expected, "{json}");
    }

    let absent = overworld_dimension_type_with(&[("timelines", None), ("default_clock", None)])
        .expect("a dimension type without timelines or a clock reads");
    assert_eq!(absent.timelines, IdSet::default());
    assert_eq!(absent.default_clock, None);

    let shipped = overworld_dimension_type_with(&[]).expect("the shipped overworld reads");
    assert_eq!(
        shipped.timelines,
        IdSet::Tag(tag_in::<Timeline>(set, "minecraft:in_overworld"))
    );
    assert_eq!(shipped.default_clock, Some(overworld_clock));

    for (field, json, named) in [
        (
            "infiniburn",
            r##""#minecraft:no_such_tag""##,
            "minecraft:no_such_tag",
        ),
        (
            "infiniburn",
            r#""minecraft:no_such_block""#,
            "minecraft:no_such_block",
        ),
        (
            "infiniburn",
            r#"["minecraft:no_such_block"]"#,
            "minecraft:no_such_block",
        ),
        (
            "timelines",
            r##""#minecraft:no_such_tag""##,
            "minecraft:no_such_tag",
        ),
        (
            "timelines",
            r#"["minecraft:no_such_timeline"]"#,
            "minecraft:no_such_timeline",
        ),
        (
            "default_clock",
            r#""minecraft:no_such_clock""#,
            "minecraft:no_such_clock",
        ),
    ] {
        let message = overworld_dimension_type_with(&[(field, Some(json))])
            .expect_err(&format!("{field}: {json} reads"));
        assert!(message.contains(named), "{field}: {message}");
    }
}

fn every_preset_parses_in_registry_context() {
    let set = test_registries();
    let presets = set
        .registry::<WorldPreset>()
        .expect("the loader parses world presets");
    let preset = |name: &str| {
        presets
            .by_name(&ResourceLocationBuf::read(name).unwrap())
            .and_then(|id| presets.get(id))
            .unwrap_or_else(|| panic!("no preset {name}"))
    };
    let overworld =
        |name: &str| &preset(name).dimensions[&"minecraft:overworld".parse().unwrap()].generator;

    let ChunkGenerator::Noise(normal) = overworld("minecraft:normal") else {
        panic!("the normal overworld is a noise generator");
    };
    let BiomeSource::MultiNoise(MultiNoiseBiomeSource::Preset(list)) = &normal.biome_source else {
        panic!("the normal overworld uses a multi-noise preset");
    };
    assert_eq!(*list, id_in(set, "minecraft:overworld"));
    assert_eq!(normal.settings, id_in(set, "minecraft:overworld"));

    let ChunkGenerator::Noise(single) = overworld("minecraft:single_biome_surface") else {
        panic!("single_biome_surface is a noise generator");
    };
    assert_eq!(
        single.biome_source,
        BiomeSource::Fixed {
            biome: id_in(set, "minecraft:plains")
        }
    );

    assert!(matches!(
        overworld("minecraft:flat"),
        ChunkGenerator::Flat(_)
    ));
    assert_eq!(preset("minecraft:flat").dimensions.len(), 3);

    assert_eq!(
        overworld("minecraft:debug_all_block_states"),
        &ChunkGenerator::Debug
    );

    for (_, name, value) in presets.iter() {
        let written = serde_json::to_string(&write_named(set, value))
            .unwrap_or_else(|e| panic!("{name} does not encode: {e}"));
        let read: WorldPreset =
            read_named(set, &written).unwrap_or_else(|e| panic!("{name} does not read back: {e}"));
        assert_eq!(&read, value, "{name} changed across an encode and a parse");
    }
}

#[test]
fn the_vanilla_registries_hold_what_the_reports_and_the_files_say() {
    the_loaded_static_registries_number_their_entries_as_the_report();
    every_registry_of_the_reports_is_loaded();
    every_dialog_type_round_trips();
    every_preset_parses_in_registry_context();
}

const BROKEN_WORLDGEN: [&str; 6] = [
    "carver",
    "feature",
    "placed_feature",
    "processor_list",
    "structure",
    "structure_set",
];

struct Refused {
    registry: &'static str,
    name: &'static str,
    json: String,
    parts: Vec<&'static str>,
}

fn chat_type(parameter: &str) -> String {
    let decoration = |parameter: &str| {
        format!(r#"{{"translation_key":"chat.type.text","parameters":["sender","{parameter}"]}}"#)
    };
    format!(
        r#"{{"chat":{},"narration":{}}}"#,
        decoration(parameter),
        decoration("content")
    )
}

fn showing_dialog(dialog: &str) -> String {
    format!(
        r#"{{"type":"minecraft:notice","title":{{"text":"t","extra":[{{"text":"x",
            "click_event":{{"action":"show_dialog","dialog":"{dialog}"}}}}]}}}}"#
    )
}

fn rotated_provider(state: &str) -> String {
    format!(r#"{{"type":"minecraft:rotated","state":"{state}"}}"#)
}

fn preset_with(overworld: &str) -> String {
    format!(r#"{{"dimensions":{{"minecraft:overworld":{overworld}}}}}"#)
}

fn refused_files() -> Vec<Refused> {
    let inline: serde_json::Value =
        serde_json::from_slice(&vanilla_file("dimension_type/overworld.json")).unwrap();
    let preset = |name: &'static str, registry: &'static str, overworld: &str| Refused {
        registry: "worldgen/world_preset",
        name,
        json: preset_with(overworld),
        parts: vec![registry, "test:no_such_name"],
    };
    vec![
        Refused {
            registry: "chat_type",
            name: "odd_chat",
            json: chat_type("victim"),
            parts: vec![
                "minecraft:chat_type",
                "minecraft/chat_type/odd_chat.json",
                "victim",
                "sender",
                "target",
                "content",
            ],
        },
        Refused {
            registry: "dialog",
            name: "odd_dialog",
            json: showing_dialog("minecraft:nowhere"),
            parts: vec!["minecraft:dialog", "minecraft:nowhere"],
        },
        Refused {
            registry: "worldgen/block_state_provider",
            name: "odd_provider",
            json: rotated_provider("minecraft:no_such_provider"),
            parts: vec!["minecraft:no_such_provider"],
        },
        Refused {
            registry: "worldgen/world_preset",
            name: "inline_preset",
            json: preset_with(&format!(
                r#"{{"type":{inline},"generator":{{"type":"minecraft:debug"}}}}"#
            )),
            parts: vec!["dimensions.minecraft:overworld.type"],
        },
        Refused {
            registry: "worldgen/world_preset",
            name: "empty_preset",
            json: "{}".to_owned(),
            parts: vec!["dimensions"],
        },
        preset(
            "preset_dimension_type",
            "minecraft:dimension_type",
            r#"{"type":"test:no_such_name","generator":{"type":"minecraft:debug"}}"#,
        ),
        preset(
            "preset_noise_settings",
            "minecraft:worldgen/noise_settings",
            r#"{"generator":{"type":"minecraft:noise","settings":"test:no_such_name","biome_source":{"type":"minecraft:the_end"}},"type":"minecraft:overworld"}"#,
        ),
        preset(
            "preset_biome",
            "minecraft:worldgen/biome",
            r#"{"generator":{"type":"minecraft:noise","biome_source":{"type":"minecraft:fixed","biome":"test:no_such_name"},"settings":"minecraft:overworld"},"type":"minecraft:overworld"}"#,
        ),
        preset(
            "preset_parameter_list",
            "minecraft:worldgen/multi_noise_biome_source_parameter_list",
            r#"{"generator":{"type":"minecraft:noise","biome_source":{"type":"minecraft:multi_noise","preset":"test:no_such_name"},"settings":"minecraft:overworld"},"type":"minecraft:overworld"}"#,
        ),
    ]
}

#[test]
fn each_wrong_file_of_one_pack_is_refused_under_its_own_name() {
    let cases = refused_files();
    let mut files: Vec<(String, String)> = cases
        .iter()
        .map(|case| {
            let path = format!("minecraft/{}/{}.json", case.registry, case.name);
            (path, case.json.clone())
        })
        .collect();
    files.extend(BROKEN_WORLDGEN.map(|registry| {
        let path = format!("test/worldgen/{registry}/broken.json");
        (path, r#"{"bad":true}"#.to_owned())
    }));
    let errors = errors_of(WithFiles::test_pack(&files).load());
    let lines: Vec<String> = errors.iter().map(ToString::to_string).collect();

    for case in &cases {
        let entry = format!("minecraft:{}", case.name);
        let text = lines
            .iter()
            .filter(|line| line.contains(&entry))
            .cloned()
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!text.is_empty(), "no line names {entry}: {lines:?}");
        for part in &case.parts {
            assert!(text.contains(part), "{entry}: {part} missing from:\n{text}");
        }
    }
    for registry in BROKEN_WORLDGEN {
        let key = format!("minecraft:worldgen/{registry}");
        let broken = format!("test/worldgen/{registry}/broken.json");
        let found: Vec<&Diagnostic> = errors
            .iter()
            .filter(|error| {
                matches!(
                    error,
                    Diagnostic::Entry { registry, entry, .. }
                        if registry.as_str() == key && entry.as_str() == "test:broken"
                )
            })
            .collect();
        let [Diagnostic::Entry { file, message, .. }] = found.as_slice() else {
            panic!("{registry}: one entry error expected: {errors:?}");
        };
        assert!(
            file.as_deref().is_some_and(|file| file.ends_with(&broken)),
            "{registry}: {file:?}"
        );
        assert!(!message.is_empty(), "{registry}: no reason");
    }
    for line in &lines {
        assert!(
            line.contains("test:broken")
                || (cases.iter()).any(|case| line.contains(&format!("minecraft:{}", case.name))),
            "an error of no case: {line}"
        );
    }
}

#[test]
fn the_valid_forms_of_the_refused_files_load() {
    let refused = load_text(&[
        ("minecraft/chat_type/fine_chat.json", &chat_type("target")),
        (
            "minecraft/dialog/odd_dialog.json",
            &showing_dialog("minecraft:odd_dialog"),
        ),
        (
            "minecraft/worldgen/block_state_provider/odd_provider.json",
            &rotated_provider("minecraft:soil_beneath_tree"),
        ),
    ]);
    assert!(refused.is_empty(), "{refused}");
}

#[test]
fn an_item_and_a_block_of_one_name_keep_their_own_numbers() {
    let set = test_registries();
    let items = set.entries::<Item>().unwrap();
    let blocks = set.entries::<Block>().unwrap();
    let stone = ResourceLocationBuf::read("minecraft:stone").unwrap();
    assert_eq!(items.by_name(&stone), Some(Item::Stone.id()));
    assert_eq!(blocks.by_name(&stone), Some(Block::Stone.id()));

    let mut differing = 0;
    for name in items.names().iter() {
        let item = items.by_name(name).unwrap();
        let Some(block) = blocks.by_name(name) else {
            continue;
        };
        assert_eq!(Item::read(name.as_str()).unwrap().id(), item, "{name}");
        assert_eq!(Block::read(name.as_str()).unwrap().id(), block, "{name}");
        differing += usize::from(item.number() != block.number());
    }
    assert!(differing > 0, "no shared name is numbered differently");
}
