use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use mcrs_minecraft_keys_generator::key_writer;
use mcrs_minecraft_keys_generator::keys::{Constants, Crates, Files, Owner, ValueType, generate};

use crate::fixture::{
    BLOCK, CATALOG_LIB, CATALOG_MANIFEST, Data, Statics, assert_refused, dirs, food_owns,
    generated, in_keys_crate, owned, reports, scratch,
};

#[test]
fn a_small_report_generates_these_files() {
    let files = generated(
        &[
            ("minecraft:block", BLOCK),
            (
                "minecraft:creative_mode_tab",
                &[
                    ("minecraft:building_blocks", 0),
                    ("minecraft:colored_blocks", 1),
                ],
            ),
        ],
        &[("minecraft:worldgen/biome", &["minecraft:plains"])],
    )
    .unwrap();

    assert_eq!(
        files.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            CATALOG_MANIFEST,
            CATALOG_LIB,
            "src/biome_keys.rs",
            "src/creative_mode_tab.rs",
            "src/lib.rs",
            "src/registry.rs",
            "src/registry_keys.rs"
        ]
    );
    assert_eq!(
        files[CATALOG_LIB],
        "use mcrs_minecraft_resource::{ResourceLocation, rl};\n\
         \n\
         #[derive(Clone, Copy, Debug)]\n\
         pub enum Names {\n\
         \x20   Listed(&'static [ResourceLocation<'static>]),\n\
         \x20   Reported,\n\
         }\n\
         \n\
         pub const STATIC_REGISTRIES: &[(ResourceLocation<'static>, Names)] = &[\n\
         \x20   (mcrs_minecraft_keys::BLOCK, Names::Listed(BLOCK_ENTRIES)),\n\
         \x20   (\n\
         \x20       mcrs_minecraft_keys::CREATIVE_MODE_TAB,\n\
         \x20       Names::Listed(mcrs_minecraft_keys::creative_mode_tab::ENTRIES),\n\
         \x20   ),\n\
         ];\n\
         \n\
         const BLOCK_ENTRIES: &[ResourceLocation<'static>] = &[rl!(\"minecraft:air\"), rl!(\"minecraft:stone\")];\n"
    );
    assert_eq!(
        files["src/lib.rs"],
        "#[rustfmt::skip]\n\
         pub mod creative_mode_tab;\n\
         #[rustfmt::skip]\n\
         pub mod registry;\n\
         \n\
         pub use registry::*;\n"
    );
    assert_eq!(
        files["src/registry.rs"],
        "use mcrs_minecraft_resource::{ResourceLocation, rl};\n\
         \n\
         pub const BLOCK: ResourceLocation<'static> = rl!(\"minecraft:block\");\n\
         pub const CREATIVE_MODE_TAB: ResourceLocation<'static> = rl!(\"minecraft:creative_mode_tab\");\n"
    );
    assert!(
        files["src/registry_keys.rs"]
            .contains("pub const BIOME: RegistryKey<crate::registry_keys::Thing>"),
        "{}",
        files["src/registry_keys.rs"]
    );
    assert_eq!(
        files["src/creative_mode_tab.rs"],
        "use mcrs_minecraft_resource::{ResourceLocation, rl};\n\
         \n\
         pub const BUILDING_BLOCKS: ResourceLocation<'static> = rl!(\"minecraft:building_blocks\");\n\
         pub const COLORED_BLOCKS: ResourceLocation<'static> = rl!(\"minecraft:colored_blocks\");\n\
         \n\
         pub const ENTRIES: &[ResourceLocation<'static>] = &[BUILDING_BLOCKS, COLORED_BLOCKS];\n"
    );
    assert_eq!(
        files["src/biome_keys.rs"],
        "use mcrs_minecraft_resource::{ResourceKey, rl};\n\
         \n\
         pub const PLAINS: ResourceKey<'static, crate::registry_keys::Thing> =\n\
         \x20   ResourceKey::new(rl!(\"minecraft:plains\"));\n"
    );
}

#[test]
fn generation_repeats_exactly() {
    let statics: Statics = &[("minecraft:block", BLOCK)];
    let data: Data = &[("minecraft:worldgen/biome", &["minecraft:plains"])];

    let first = generated(statics, data).unwrap();
    assert_eq!(first, generated(statics, data).unwrap());
    assert!(!first.is_empty());
}

#[test]
fn reports_that_disagree_stop_generation() {
    let statics: Statics = &[("minecraft:block", BLOCK)];
    let data: Data = &[("minecraft:worldgen/biome", &["minecraft:plains"])];

    let (registries, mut datapack, names) = reports(statics, data);
    datapack.registries.remove("minecraft:block");
    assert_refused(
        generate(
            &registries,
            &datapack,
            &names,
            &[],
            &Crates::default(),
            &dirs(),
        ),
        &["minecraft:block"],
    );

    let (registries, mut datapack, names) = reports(statics, data);
    datapack.registries.remove("minecraft:worldgen/biome");
    assert_refused(
        generate(
            &registries,
            &datapack,
            &names,
            &[],
            &Crates::default(),
            &dirs(),
        ),
        &["minecraft:worldgen/biome"],
    );

    let (registries, datapack, mut names) = reports(statics, data);
    names.entries.remove("minecraft:worldgen/biome");
    assert_refused(
        generate(
            &registries,
            &datapack,
            &names,
            &[],
            &Crates::default(),
            &dirs(),
        ),
        &["minecraft:worldgen/biome"],
    );

    let (registries, datapack, mut names) = reports(statics, data);
    names
        .entries
        .insert("minecraft:block".to_owned(), BTreeSet::new());
    assert_refused(
        generate(
            &registries,
            &datapack,
            &names,
            &[],
            &Crates::default(),
            &dirs(),
        ),
        &["minecraft:block"],
    );

    assert_refused(
        generated(
            &[(
                "minecraft:block",
                &[("minecraft:air", 0), ("minecraft:stone", 2)],
            )],
            &[],
        ),
        &["minecraft:block", "minecraft:stone"],
    );
}

#[test]
fn an_owned_registry_is_keyed_in_its_owner() {
    let files = owned(
        &[("minecraft:block", BLOCK)],
        &[("minecraft:worldgen/biome", &["minecraft:plains"])],
        &[Owner {
            registry: "minecraft:worldgen/biome",
            krate: "mcrs_minecraft_biome",
            value: ValueType::Marker("Biome"),
            constants: Constants::Both,
        }],
    )
    .unwrap();

    assert!(!files["src/registry.rs"].contains("Biome"));
    assert!(!files.contains_key("src/biome.rs"));
    assert_eq!(
        files["crates/data/worldgen/mcrs_minecraft_biome/src/registry_keys.rs"],
        "use mcrs_minecraft_resource::{Registered, RegistryKey, rl};\n\
         \n\
         pub enum Biome {}\n\
         \n\
         pub const BIOME: RegistryKey<crate::registry_keys::Biome> =\n\
         \x20   <crate::registry_keys::Biome as Registered>::REGISTRY;\n\
         impl Registered for crate::registry_keys::Biome {\n\
         \x20   const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!(\"minecraft:worldgen/biome\"));\n\
         }\n"
    );
    assert!(
        files["crates/data/worldgen/mcrs_minecraft_biome/src/biome_keys.rs"].contains(
            "pub const PLAINS: ResourceKey<'static, crate::registry_keys::Biome> =\n    ResourceKey::new(rl!(\"minecraft:plains\"));"
        )
    );
    assert!(!files[CATALOG_MANIFEST].contains("mcrs_minecraft_biome"));
}

#[test]
fn a_marker_registry_is_an_empty_enum_in_its_owner() {
    let files = owned(
        &[("minecraft:block", BLOCK)],
        &[("minecraft:worldgen/biome", &["minecraft:plains"])],
        &[Owner {
            registry: "minecraft:worldgen/biome",
            krate: "mcrs_minecraft_biome",
            value: ValueType::Marker("Biome"),
            constants: Constants::Both,
        }],
    )
    .unwrap();

    assert_eq!(
        files["crates/data/worldgen/mcrs_minecraft_biome/src/registry_keys.rs"],
        "use mcrs_minecraft_resource::{Registered, RegistryKey, rl};\n\
         \n\
         pub enum Biome {}\n\
         \n\
         pub const BIOME: RegistryKey<crate::registry_keys::Biome> =\n\
         \x20   <crate::registry_keys::Biome as Registered>::REGISTRY;\n\
         impl Registered for crate::registry_keys::Biome {\n\
         \x20   const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!(\"minecraft:worldgen/biome\"));\n\
         }\n"
    );
    assert!(
        files["crates/data/worldgen/mcrs_minecraft_biome/src/biome_keys.rs"]
            .contains("ResourceKey<'static, crate::registry_keys::Biome>")
    );
}

#[test]
fn an_owned_static_registry_is_an_enum_of_its_entries() {
    let files = owned(
        &[(
            "minecraft:fruit",
            &[
                ("minecraft:zebra", 0),
                ("minecraft:apple", 1),
                ("minecraft:music_disc_5", 2),
            ],
        )],
        &[],
        &[Owner {
            registry: "minecraft:fruit",
            krate: "mcrs_minecraft_food",
            value: ValueType::Enum("Fruit"),
            constants: Constants::Both,
        }],
    )
    .unwrap();

    assert_eq!(
        files["crates/mcrs_minecraft_food/src/fruit_keys.rs"],
        "use mcrs_minecraft_resource::{Registered, RegistryKey, rl};\n\
         \n\
         mcrs_minecraft_registries::static_registry! {\n\
         \x20   pub enum Fruit;\n\
         \x20   Zebra = \"minecraft:zebra\",\n\
         \x20   Apple = \"minecraft:apple\",\n\
         \x20   MusicDisc5 = \"minecraft:music_disc_5\",\n\
         }\n\
         \n\
         impl Registered for Fruit {\n\
         \x20   const REGISTRY: RegistryKey<Self> = RegistryKey::new(rl!(\"minecraft:fruit\"));\n\
         }\n"
    );
    let module = &files["crates/mcrs_minecraft_food/src/registry_keys.rs"];
    assert!(!module.contains("pub mod "), "{module}");
    assert!(!module.contains("pub use "), "{module}");
    assert!(!module.contains("impl Registered"), "{module}");
    assert!(files[CATALOG_LIB].contains(
        "&[(\n    mcrs_minecraft_food::registry_keys::FRUIT.location(),\n    Names::Listed(mcrs_minecraft_food::fruit_keys::Fruit::ENTRIES),\n)];\n"
    ));
    assert!(files[CATALOG_MANIFEST].contains("\nmcrs_minecraft_food.workspace = true\n"));
}

#[test]
fn a_registry_is_an_enum_exactly_when_it_is_static_with_entries() {
    let owner = |registry, value| Owner {
        registry,
        krate: "mcrs_minecraft_food",
        value,
        constants: Constants::Both,
    };
    let statics: Statics = &[("minecraft:none", &[]), ("minecraft:block", BLOCK)];
    let data: Data = &[("minecraft:worldgen/biome", &["minecraft:plains"])];
    for (registry, value) in [
        ("minecraft:none", ValueType::Enum("Fruit")),
        ("minecraft:worldgen/biome", ValueType::Enum("Fruit")),
        ("minecraft:block", ValueType::Marker("Block")),
        ("minecraft:none", ValueType::Reported("Fruit")),
        ("minecraft:worldgen/biome", ValueType::Reported("Fruit")),
    ] {
        assert_refused(owned(statics, data, &[owner(registry, value)]), &[registry]);
    }
}

#[test]
fn a_reported_registry_is_an_empty_enum_with_the_read_keys_and_no_listed_names() {
    let files = owned(
        &[(
            "minecraft:sound_event",
            &[
                ("minecraft:music.game", 1),
                ("minecraft:block.stone.break", 0),
            ],
        )],
        &[],
        &[Owner {
            registry: "minecraft:sound_event",
            krate: "mcrs_minecraft_food",
            value: ValueType::Reported("SoundEvent"),
            constants: Constants::Keys,
        }],
    )
    .unwrap();

    let module = &files["crates/mcrs_minecraft_food/src/registry_keys.rs"];
    assert!(module.contains("pub enum SoundEvent {}\n"), "{module}");
    assert_eq!(
        files["crates/mcrs_minecraft_food/src/sound_event_keys.rs"],
        "use mcrs_minecraft_resource::{ResourceKey, rl};\n\
         \n\
         pub const MUSIC_GAME: ResourceKey<'static, crate::registry_keys::SoundEvent> =\n\
         \x20   ResourceKey::new(rl!(\"minecraft:music.game\"));\n"
    );
    assert!(
        files[CATALOG_LIB].contains(
            "mcrs_minecraft_food::registry_keys::SOUND_EVENT.location(),\n    Names::Reported,\n"
        ),
        "{}",
        files[CATALOG_LIB]
    );
}

#[test]
fn two_entries_of_one_variant_name_stop_generation() {
    let result = owned(
        &[(
            "minecraft:fruit",
            &[("minecraft:foo_1_2", 0), ("minecraft:foo_12", 1)],
        )],
        &[],
        &[Owner {
            registry: "minecraft:fruit",
            krate: "mcrs_minecraft_food",
            value: ValueType::Enum("Fruit"),
            constants: Constants::Both,
        }],
    );
    assert_refused(result, &["minecraft:foo_1_2", "minecraft:foo_12", "Foo12"]);
}

fn food_key_crate() -> Files {
    let (registries, datapack, names) =
        reports(&[("minecraft:fruit", &[("minecraft:apple", 0)])], &[]);
    let owner = Owner {
        registry: "minecraft:fruit",
        krate: "mcrs_minecraft_food",
        value: ValueType::Enum("Fruit"),
        constants: Constants::Both,
    };
    let crates = Crates {
        key_crates: BTreeSet::from(["mcrs_minecraft_food".to_owned()]),
        ..Crates::default()
    };
    generate(&registries, &datapack, &names, &[owner], &crates, &dirs()).unwrap()
}

#[test]
fn a_key_crate_gets_its_lib_and_the_static_registry_macro_of_its_own_crate() {
    let files = food_key_crate();

    assert_eq!(
        files["crates/mcrs_minecraft_food/src/lib.rs"],
        "#[rustfmt::skip]\n\
         pub mod fruit_keys;\n\
         #[rustfmt::skip]\n\
         pub mod registry_keys;\n"
    );
    assert!(
        files["crates/mcrs_minecraft_food/src/fruit_keys.rs"]
            .contains("mcrs_minecraft_static_registry::static_registry! {\n"),
    );
}

#[test]
fn a_source_of_a_key_crate_that_the_generator_no_longer_writes_is_deleted() {
    let root = scratch("keys-key-crate");
    let src = root.join("crates/mcrs_minecraft_food/src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("old.rs"), "").unwrap();

    key_writer::write(&root, &food_key_crate(), &dirs()).unwrap();

    assert!(!src.join("old.rs").exists());
    assert!(src.join("lib.rs").is_file());
}

#[test]
fn an_owner_gets_only_the_constant_files_its_row_asks_for() {
    let data: Data = &[("minecraft:worldgen/biome", &["minecraft:plains"])];
    let rows = [
        (Constants::None, false, false),
        (Constants::Keys, true, false),
        (Constants::Tags, false, true),
        (Constants::Both, true, true),
    ];
    for (constants, keys, tags) in rows {
        let (registries, datapack, mut names) = reports(&[], data);
        names.tags = BTreeMap::from([(
            "minecraft:worldgen/biome".to_owned(),
            BTreeSet::from(["minecraft:is_ocean".to_owned()]),
        )]);

        let files = generate(
            &registries,
            &datapack,
            &names,
            &food_owns(data, constants),
            &Crates::default(),
            &dirs(),
        )
        .unwrap();

        let held = |module: &str| {
            files.contains_key(&format!("crates/mcrs_minecraft_food/src/{module}.rs"))
        };
        assert_eq!(held("biome_keys"), keys);
        assert_eq!(held("biome_tag_keys"), tags);
        assert!(held("registry_keys"));
    }
}

#[test]
fn a_data_registry_that_no_crate_owns_gets_no_name_and_no_constant_files() {
    let (registries, datapack, mut names) =
        reports(&[], &[("minecraft:worldgen/biome", &["minecraft:plains"])]);
    names.tags = BTreeMap::from([(
        "minecraft:worldgen/biome".to_owned(),
        BTreeSet::from(["minecraft:is_ocean".to_owned()]),
    )]);

    let files = generate(
        &registries,
        &datapack,
        &names,
        &[],
        &Crates::default(),
        &dirs(),
    )
    .map(in_keys_crate)
    .unwrap();

    assert!(!files["src/registry.rs"].contains("BIOME"));
    assert!(!files.contains_key("src/biome.rs"));
    assert!(!files.contains_key("src/biome_tags.rs"));
}

#[test]
fn an_enum_row_without_the_keys_stops_generation() {
    let result = owned(
        &[("minecraft:fruit", &[("minecraft:apple", 0)])],
        &[],
        &[Owner {
            registry: "minecraft:fruit",
            krate: "mcrs_minecraft_food",
            value: ValueType::Enum("Fruit"),
            constants: Constants::Tags,
        }],
    );

    assert_refused(result, &["minecraft:fruit"]);
}

#[test]
fn an_owner_of_an_unknown_registry_stops_generation() {
    let owner = |registry| Owner {
        registry,
        krate: "mcrs_minecraft_biome",
        value: ValueType::Marker("Biome"),
        constants: Constants::Both,
    };
    let data: Data = &[("minecraft:worldgen/biome", &["minecraft:plains"])];
    assert_refused(
        owned(&[], data, &[owner("minecraft:nothing")]),
        &["minecraft:nothing"],
    );
    assert_refused(
        owned(
            &[],
            data,
            &[
                owner("minecraft:worldgen/biome"),
                owner("minecraft:worldgen/biome"),
            ],
        ),
        &["minecraft:worldgen/biome"],
    );
}

#[test]
fn the_catalog_lists_static_registries_in_the_order_of_the_registry_table() {
    let statics: Statics = &[("minecraft:sound_event", BLOCK), ("minecraft:block", BLOCK)];

    let files = generated(statics, &[]).unwrap();
    let catalog = &files[CATALOG_LIB];
    let sound_event = catalog.find("mcrs_minecraft_keys::SOUND_EVENT").unwrap();
    let block = catalog.find("mcrs_minecraft_keys::BLOCK").unwrap();
    assert!(sound_event < block, "{catalog}");
}

#[test]
fn a_static_registry_without_entries_is_listed_and_has_no_module() {
    let files = generated(&[("minecraft:none", &[]), ("minecraft:block", BLOCK)], &[]).unwrap();

    assert!(files[CATALOG_LIB].contains("    (mcrs_minecraft_keys::NONE, Names::Listed(&[])),\n"));
    assert!(
        files[CATALOG_LIB]
            .contains("    (mcrs_minecraft_keys::BLOCK, Names::Listed(BLOCK_ENTRIES)),\n")
    );
    assert!(!files.contains_key("src/none.rs"));
    assert!(!files.contains_key("src/block.rs"));
}

#[test]
fn an_owner_that_depends_on_the_catalog_is_left_out_of_it() {
    let (registries, datapack, names) = reports(
        &[("minecraft:block", BLOCK)],
        &[("minecraft:chat_type", &["minecraft:chat"])],
    );
    let owner = |registry, value| Owner {
        registry,
        krate: "mcrs_minecraft_game_registries",
        value,
        constants: Constants::Both,
    };
    let crates = Crates {
        above_catalog: BTreeSet::from(["mcrs_minecraft_game_registries".to_owned()]),
        ..Crates::default()
    };

    let files = generate(
        &registries,
        &datapack,
        &names,
        &[owner("minecraft:chat_type", ValueType::Marker("ChatType"))],
        &crates,
        &dirs(),
    )
    .unwrap();
    assert!(
        files.contains_key(
            "crates/data/registry/mcrs_minecraft_game_registries/src/registry_keys.rs"
        )
    );
    assert!(!files[CATALOG_LIB].contains("mcrs_minecraft_game_registries"));
    assert!(!files[CATALOG_MANIFEST].contains("mcrs_minecraft_game_registries"));

    assert_refused(
        generate(
            &registries,
            &datapack,
            &names,
            &[owner("minecraft:block", ValueType::Enum("Block"))],
            &crates,
            &dirs(),
        ),
        &["minecraft:block", "mcrs_minecraft_game_registries"],
    );
}

#[test]
fn an_owner_that_lists_its_own_static_registries_is_left_out_of_the_catalog() {
    let (registries, datapack, names) = reports(&[("minecraft:block", BLOCK)], &[]);
    let owner = Owner {
        registry: "minecraft:block",
        krate: "mcrs_minecraft_worldgen_block",
        value: ValueType::Enum("Block"),
        constants: Constants::Both,
    };
    let crates = Crates {
        own_lists: BTreeSet::from(["mcrs_minecraft_worldgen_block".to_owned()]),
        ..Crates::default()
    };

    let mut files = generate(&registries, &datapack, &names, &[owner], &crates, &dirs()).unwrap();
    key_writer::format(&mut files).unwrap();
    assert!(!files[CATALOG_LIB].contains("mcrs_minecraft_worldgen_block"));
    assert!(!files[CATALOG_MANIFEST].contains("mcrs_minecraft_worldgen_block"));
    let module = &files["crates/mcrs_minecraft_worldgen_block/src/registry_keys.rs"];
    assert!(
        module.contains("&[(BLOCK.location(), crate::block_keys::Block::ENTRIES)]"),
        "{module}"
    );
}
