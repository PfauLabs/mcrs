#![cfg(test)]

use mcrs_minecraft_vanilla_block_place::BlockPickItems;
use mcrs_voxel::BlockStateId;

fn blocks() -> &'static mcrs_minecraft_block::definition::Blocks {
    &mcrs_minecraft_registry_fixtures::test_corpus().0
}

fn state(name: &str, values: &[(&str, &str)]) -> BlockStateId {
    let entry = blocks().block(&format!("minecraft:{name}")).unwrap();
    values
        .iter()
        .fold(entry.default_state_id, |state, (property, value)| {
            entry.with_text(state, property, value).unwrap()
        })
}

#[test]
fn pck_blk_002_003_the_pick_item_of_a_block_state() {
    let (blocks, items) = &mcrs_minecraft_registry_fixtures::test_corpus();
    let table = BlockPickItems::new(blocks, items);
    let picked = |name: &str, values: &[(&str, &str)]| {
        let item = table.item_of(blocks, state(name, values))?;
        Some(items.get(item)?.identifier.as_str().to_owned())
    };
    let cases: &[(&str, &[(&str, &str)], Option<&str>)] = &[
        ("stone", &[], Some("minecraft:stone")),
        ("oak_wall_sign", &[], Some("minecraft:oak_sign")),
        ("wall_torch", &[], Some("minecraft:torch")),
        ("wheat", &[("age", "7")], Some("minecraft:wheat_seeds")),
        ("flower_pot", &[], Some("minecraft:flower_pot")),
        ("potted_poppy", &[], Some("minecraft:poppy")),
        ("potted_azalea_bush", &[], Some("minecraft:azalea")),
        (
            "potted_flowering_azalea_bush",
            &[],
            Some("minecraft:flowering_azalea"),
        ),
        (
            "attached_pumpkin_stem",
            &[],
            Some("minecraft:pumpkin_seeds"),
        ),
        ("attached_melon_stem", &[], Some("minecraft:melon_seeds")),
        ("tall_seagrass", &[], Some("minecraft:seagrass")),
        ("bamboo_sapling", &[], Some("minecraft:bamboo")),
        ("big_dripleaf_stem", &[], Some("minecraft:big_dripleaf")),
        ("kelp_plant", &[], Some("minecraft:kelp")),
        ("weeping_vines_plant", &[], Some("minecraft:weeping_vines")),
        (
            "twisting_vines_plant",
            &[],
            Some("minecraft:twisting_vines"),
        ),
        ("cave_vines_plant", &[], Some("minecraft:glow_berries")),
        ("water_cauldron", &[], Some("minecraft:cauldron")),
        ("lava_cauldron", &[], Some("minecraft:cauldron")),
        ("powder_snow_cauldron", &[], Some("minecraft:cauldron")),
        ("candle_cake", &[], Some("minecraft:cake")),
        ("red_candle_cake", &[], Some("minecraft:cake")),
        (
            "piston_head",
            &[("type", "normal")],
            Some("minecraft:piston"),
        ),
        (
            "piston_head",
            &[("type", "sticky")],
            Some("minecraft:sticky_piston"),
        ),
        ("air", &[], None),
        ("cave_air", &[], None),
        ("void_air", &[], None),
        ("end_portal", &[], None),
        ("nether_portal", &[], None),
        ("end_gateway", &[], None),
        ("moving_piston", &[], None),
        ("frosted_ice", &[], None),
        ("soul_fire", &[], None),
        ("water", &[], None),
        ("lava", &[], None),
    ];
    for &(name, values, expected) in cases {
        assert_eq!(
            picked(name, values).as_deref(),
            expected,
            "{name} {values:?}"
        );
    }
    let walls = blocks
        .blocks()
        .iter()
        .filter(|entry| entry.identifier.as_str().contains("wall_"))
        .collect::<Vec<_>>();
    assert_eq!(walls.len(), 63);
    for entry in walls {
        assert!(
            table.item_of(blocks, entry.default_state_id).is_some(),
            "{}",
            entry.identifier
        );
    }
}
