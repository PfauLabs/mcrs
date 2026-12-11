use crate::fixture::{BLOCK, Refusal, assert_refused, constants, generated};

#[test]
fn digit_names_take_their_word() {
    let files = generated(
        &[(
            "minecraft:command_argument_type",
            &[("brigadier:bool", 0), ("minecraft:entity", 1)],
        )],
        &[(
            "minecraft:jukebox_song",
            &[
                "minecraft:11",
                "minecraft:13",
                "minecraft:5",
                "minecraft:music.overworld.forest",
                "minecraft:music_disc_5",
            ],
        )],
    )
    .unwrap();

    assert_eq!(
        constants(&files, "src/jukebox_song_keys.rs"),
        [
            "ELEVEN",
            "THIRTEEN",
            "FIVE",
            "MUSIC_OVERWORLD_FOREST",
            "MUSIC_DISC_5"
        ]
    );
    assert_eq!(
        constants(&files, "src/command_argument_type.rs"),
        ["BRIGADIER_BOOL", "ENTITY"]
    );
    assert!(
        files["src/jukebox_song_keys.rs"].contains("ResourceKey::new(rl!(\"minecraft:5\"))"),
        "{}",
        files["src/jukebox_song_keys.rs"]
    );
}

#[test]
fn a_constant_collision_stops_generation() {
    let cases: [Refusal; 2] = [
        (
            &[],
            &[(
                "minecraft:worldgen/biome",
                &["minecraft:a/b", "minecraft:a_b"],
            )],
            &["minecraft:a/b", "minecraft:a_b"],
        ),
        (
            &[("minecraft:creative_mode_tab", &[("minecraft:entries", 0)])],
            &[],
            &["minecraft:entries", "ENTRIES"],
        ),
    ];
    for (statics, data, expected) in cases {
        assert_refused(generated(statics, data), expected);
    }
}

#[test]
fn an_unmapped_name_stops_generation() {
    let cases: [Refusal; 4] = [
        (
            &[],
            &[("minecraft:worldgen/biome", &["minecraft:7"])],
            &["minecraft:7"],
        ),
        (
            &[],
            &[("minecraft:worldgen/biome", &["minecraft:7up"])],
            &["minecraft:7up"],
        ),
        (
            &[],
            &[("minecraft:worldgen/biome", &["other:x"])],
            &["other:x"],
        ),
        (
            &[("minecraft:creative_mode_tab", &[("other:y", 0)])],
            &[],
            &["other:y"],
        ),
    ];
    for (statics, data, expected) in cases {
        assert_refused(generated(statics, data), expected);
    }
}

#[test]
fn the_same_name_in_two_registries_is_two_constants() {
    let files = generated(
        &[
            ("minecraft:creative_mode_tab", BLOCK),
            (
                "minecraft:command_argument_type",
                &[
                    ("minecraft:air", 0),
                    ("minecraft:apple", 1),
                    ("minecraft:stone", 2),
                ],
            ),
        ],
        &[],
    )
    .unwrap();

    assert_eq!(
        constants(&files, "src/creative_mode_tab.rs"),
        ["AIR", "STONE"]
    );
    assert_eq!(
        constants(&files, "src/command_argument_type.rs"),
        ["AIR", "APPLE", "STONE"]
    );
    assert!(
        files["src/command_argument_type.rs"]
            .contains("pub const AIR: ResourceLocation<'static> = rl!(\"minecraft:air\");")
    );
}

#[test]
fn registries_are_named_from_their_path() {
    let rows = [
        ("minecraft:block", "block", "BLOCK"),
        (
            "minecraft:dimension_type",
            "dimension_type",
            "DIMENSION_TYPE",
        ),
        (
            "minecraft:worldgen/placed_feature",
            "placed_feature",
            "PLACED_FEATURE",
        ),
    ];
    for (registry, module, key) in rows {
        let files = generated(&[], &[(registry, &["minecraft:x"])]).unwrap();
        assert!(
            files.contains_key(&format!("src/{module}_keys.rs")),
            "{registry}"
        );
        let names = &files["src/registry_keys.rs"];
        assert!(
            names.contains(&format!("pub const {key}: RegistryKey<")),
            "{names}"
        );
    }

    assert_refused(
        generated(
            &[],
            &[
                ("minecraft:carver", &["minecraft:x"]),
                ("minecraft:worldgen/carver", &["minecraft:x"]),
            ],
        ),
        &["minecraft:carver", "minecraft:worldgen/carver"],
    );
    assert_refused(
        generated(&[], &[("other:thing", &["minecraft:x"])]),
        &["other:thing"],
    );
}
