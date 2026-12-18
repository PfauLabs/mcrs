use mcrs_minecraft_keys_generator::KeysError;
use mcrs_minecraft_keys_generator::key_writer;
use mcrs_minecraft_keys_generator::keys::{Constants, Crates};
use mcrs_minecraft_keys_generator::keys::{Files, generate};

use crate::fixture::{
    BLOCK, CATALOG_LIB, CATALOG_MANIFEST, Data, Statics, assert_refused, constants, dirs,
    food_owns, generated, in_food_crate, in_keys_crate, reports, without_header,
};

#[test]
fn static_constants_follow_protocol_ids() {
    let entries: &[(&str, u16)] = &[
        ("minecraft:zebra", 0),
        ("minecraft:apple", 1),
        ("minecraft:mango", 2),
    ];
    let files = generated(
        &[
            ("minecraft:creative_mode_tab", entries),
            ("minecraft:fruit", entries),
        ],
        &[],
    )
    .unwrap();

    assert_eq!(
        constants(&files, "src/creative_mode_tab.rs"),
        ["ZEBRA", "APPLE", "MANGO"]
    );
    assert!(files[CATALOG_LIB].contains(
        "const FRUIT_ENTRIES: &[ResourceLocation<'static>] = &[\n\
         \x20   rl!(\"minecraft:zebra\"),\n\
         \x20   rl!(\"minecraft:apple\"),\n\
         \x20   rl!(\"minecraft:mango\"),\n\
         ];\n"
    ));
}

#[test]
fn loot_tables_of_blocks_and_entities_get_no_constants() {
    let files = generated(
        &[],
        &[(
            "minecraft:loot_table",
            &[
                "minecraft:blocks/stone",
                "minecraft:chests/simple_dungeon",
                "minecraft:entities/zombie",
                "minecraft:gameplay/fishing",
            ],
        )],
    )
    .unwrap();

    assert_eq!(
        constants(&files, "src/loot_table_keys.rs"),
        ["CHESTS_SIMPLE_DUNGEON", "GAMEPLAY_FISHING"]
    );
}

#[test]
fn loot_tables_of_only_blocks_get_no_module() {
    let files = generated(
        &[],
        &[("minecraft:loot_table", &["minecraft:blocks/stone"])],
    )
    .unwrap();

    assert!(!files.contains_key("src/loot_table_keys.rs"));
    assert!(files["src/registry_keys.rs"].contains("pub const LOOT_TABLE: RegistryKey<"));
}

#[test]
fn a_registry_without_entries_gets_its_name_and_no_constants() {
    let files = generated(
        &[],
        &[
            ("minecraft:item_modifier", &[]),
            ("minecraft:worldgen/biome", &["minecraft:plains"]),
        ],
    )
    .unwrap();

    assert!(files["src/registry_keys.rs"].contains("pub const ITEM_MODIFIER: RegistryKey<"));
    assert!(!files.contains_key("src/item_modifier_keys.rs"));
    assert!(files.contains_key("src/biome_keys.rs"));
}

#[test]
fn recipe_and_advancement_get_no_constants() {
    let files = generated(
        &[],
        &[
            ("minecraft:advancement", &["minecraft:story/root"]),
            ("minecraft:recipe", &["minecraft:stick"]),
            ("minecraft:worldgen/biome", &["minecraft:plains"]),
        ],
    )
    .unwrap();

    assert!(files["src/registry_keys.rs"].contains("pub const ADVANCEMENT: RegistryKey<"));
    assert!(files["src/registry_keys.rs"].contains("pub const RECIPE: RegistryKey<"));
    assert!(!files.contains_key("src/advancement_keys.rs"));
    assert!(!files.contains_key("src/recipe_keys.rs"));
    assert!(files.contains_key("src/biome_keys.rs"));
}

fn generated_with_tags(
    statics: Statics,
    data: Data,
    tags: &[(&str, &[&str])],
) -> Result<Files, KeysError> {
    let (registries, datapack, mut names) = reports(statics, data);
    names.tags = tags
        .iter()
        .map(|(registry, tags)| {
            (
                (*registry).to_owned(),
                tags.iter().map(|tag| (*tag).to_owned()).collect(),
            )
        })
        .collect();
    generate(
        &registries,
        &datapack,
        &names,
        &food_owns(data, Constants::Both),
        &Crates::default(),
        &dirs(),
    )
    .and_then(|mut files| key_writer::format(&mut files).map(|()| without_header(files)))
    .map(in_keys_crate)
    .map(in_food_crate)
}

#[test]
fn a_registry_without_tags_gets_no_tag_module() {
    let files = generated_with_tags(
        &[("minecraft:block", BLOCK)],
        &[("minecraft:worldgen/biome", &["minecraft:plains"])],
        &[
            ("minecraft:block", &["minecraft:logs"]),
            ("minecraft:worldgen/biome", &[]),
        ],
    )
    .unwrap();

    assert_eq!(
        files.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            CATALOG_MANIFEST,
            CATALOG_LIB,
            "src/biome_keys.rs",
            "src/lib.rs",
            "src/registry.rs",
            "src/registry_keys.rs"
        ]
    );
    assert!(!files["src/lib.rs"].contains("block_tags"));
}

#[test]
fn tag_constants_sort_by_name() {
    let files = generated_with_tags(
        &[],
        &[("minecraft:worldgen/biome", &["minecraft:plains"])],
        &[(
            "minecraft:worldgen/biome",
            &[
                "minecraft:is_ocean",
                "minecraft:has_structure/village",
                "minecraft:allows_surface_slime_spawns",
            ],
        )],
    )
    .unwrap();

    assert_eq!(
        constants(&files, "src/biome_tag_keys.rs"),
        [
            "ALLOWS_SURFACE_SLIME_SPAWNS",
            "HAS_STRUCTURE_VILLAGE",
            "IS_OCEAN"
        ]
    );
    assert!(
        files["src/biome_tag_keys.rs"]
            .contains("TagKey::new(rl!(\"minecraft:has_structure/village\"))"),
        "{}",
        files["src/biome_tag_keys.rs"]
    );
}

#[test]
fn tags_that_cannot_be_named_stop_generation() {
    let biome: Data = &[("minecraft:worldgen/biome", &["minecraft:plains"])];
    assert_refused(
        generated_with_tags(&[], biome, &[("minecraft:item", &["minecraft:logs"])]),
        &["minecraft:item"],
    );
    assert_refused(
        generated_with_tags(
            &[],
            biome,
            &[(
                "minecraft:worldgen/biome",
                &["minecraft:a/b", "minecraft:a_b"],
            )],
        ),
        &["minecraft:a/b", "minecraft:a_b"],
    );
    assert_refused(
        generated_with_tags(
            &[],
            &[
                ("minecraft:biome", &["minecraft:x"]),
                ("minecraft:biome_tags", &["minecraft:x"]),
            ],
            &[("minecraft:biome", &["minecraft:logs"])],
        ),
        &["minecraft:biome", "minecraft:biome_tags", "biome_tags"],
    );
}

fn tag_file<R>(
    registry: mcrs_minecraft_resource::RegistryKey<R>,
    tag: mcrs_minecraft_resource::TagKey<'static, R>,
) -> String {
    let location = tag.location();
    format!(
        "{}/tags/{}/{}.json",
        location.namespace(),
        registry.path(),
        location.path()
    )
}

#[test]
fn generated_tags_name_their_shipped_files() {
    use mcrs_minecraft_block_key::{block_tag_keys, registry_keys::BLOCK};
    use mcrs_minecraft_item_key::{item_tag_keys, registry_keys::ITEM};
    use mcrs_minecraft_worldgen_key::{biome_tag_keys, registry_keys::BIOME};

    let vanilla =
        mcrs_minecraft_client_jar::vanilla_dir().expect("the vanilla data pack is installed");
    let rows = [
        (
            tag_file(BLOCK, block_tag_keys::MINEABLE_PICKAXE),
            "minecraft/tags/block/mineable/pickaxe.json",
        ),
        (
            tag_file(BLOCK, block_tag_keys::LOGS),
            "minecraft/tags/block/logs.json",
        ),
        (
            tag_file(ITEM, item_tag_keys::LOGS),
            "minecraft/tags/item/logs.json",
        ),
        (
            tag_file(BIOME, biome_tag_keys::IS_OCEAN),
            "minecraft/tags/worldgen/biome/is_ocean.json",
        ),
    ];
    for (asset_path, expected) in rows {
        assert_eq!(asset_path, expected);
        let file = vanilla.join(
            asset_path
                .strip_prefix("minecraft/")
                .expect("a tag of the minecraft namespace"),
        );
        assert!(file.is_file(), "{} is not shipped", file.display());
    }
}
