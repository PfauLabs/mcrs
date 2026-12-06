use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_environment_key::registry_keys::Timeline;
use mcrs_minecraft_game_registries::registry_load::test_registries;
use mcrs_minecraft_registries::IdSet;
use mcrs_minecraft_worldgen_key::registry_keys::Biome;

use crate::common::{read_named, tag_members};

#[test]
fn the_loaded_set_holds_ordered_tags_of_every_registry() {
    assert_eq!(
        tag_members::<Block>(test_registries(), "minecraft:mineable/pickaxe")[..4],
        [
            "minecraft:stone",
            "minecraft:granite",
            "minecraft:polished_granite",
            "minecraft:diorite"
        ]
    );
    assert_eq!(
        tag_members::<Timeline>(test_registries(), "minecraft:in_overworld"),
        [
            "minecraft:villager_schedule",
            "minecraft:day",
            "minecraft:moon",
            "minecraft:early_game"
        ]
    );
    assert_eq!(
        tag_members::<Biome>(test_registries(), "minecraft:is_savanna"),
        [
            "minecraft:savanna",
            "minecraft:savanna_plateau",
            "minecraft:windswept_savanna"
        ]
    );
}

#[test]
fn a_block_tag_named_by_a_predicate_resolves_to_its_members() {
    let set = test_registries();
    let stones: IdSet<Block> = read_named(set, r##""#minecraft:base_stone_overworld""##).unwrap();
    let tags = set.tags::<Block>().unwrap();
    assert!(stones.contains(&tags, Block::Stone.id()));
    assert!(!stones.contains(&tags, Block::Dirt.id()));
}
