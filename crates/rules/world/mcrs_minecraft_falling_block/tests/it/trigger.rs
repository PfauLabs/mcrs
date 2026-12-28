use crate::fixture::GRAVITY;
use crate::fixture::TABLE;
use crate::fixture::state;
use crate::{landing, start};

fn fbk_trg_004_a_state_is_free_when_replaceable_fire_water_or_lava() {
    let cases = [
        ("minecraft:air", &[][..], true),
        ("minecraft:void_air", &[], true),
        ("minecraft:short_grass", &[], true),
        ("minecraft:snow", &[("layers", "1")], true),
        ("minecraft:snow", &[("layers", "8")], true),
        ("minecraft:fire", &[], true),
        ("minecraft:soul_fire", &[], true),
        ("minecraft:water", &[], true),
        ("minecraft:water", &[("level", "3")], true),
        ("minecraft:lava", &[], true),
        ("minecraft:stone", &[], false),
        ("minecraft:oak_slab", &[("waterlogged", "true")], false),
        ("minecraft:torch", &[], false),
    ];
    for (block, properties, free) in cases {
        assert_eq!(
            TABLE.is_free(state(block, properties)),
            free,
            "{block} {properties:?}"
        );
    }
}

fn fbk_trg_001_the_default_gravity_blocks_fall_onto_a_free_state() {
    let air = state("minecraft:air", &[]);
    let stone = state("minecraft:stone", &[]);
    let cases = [
        ("minecraft:sand", true),
        ("minecraft:red_sand", true),
        ("minecraft:gravel", true),
        ("minecraft:white_concrete_powder", true),
        ("minecraft:black_concrete_powder", true),
        ("minecraft:anvil", true),
        ("minecraft:damaged_anvil", true),
        ("minecraft:suspicious_sand", true),
        ("minecraft:suspicious_gravel", true),
        ("minecraft:dragon_egg", false),
        ("minecraft:white_concrete", false),
        ("minecraft:stone", false),
    ];
    for (block, falls) in cases {
        let gravity = state(block, &[]);
        assert_eq!(GRAVITY.falls(gravity, air), falls, "{block} over air");
        assert!(!GRAVITY.falls(gravity, stone), "{block} over stone");
    }
}

#[test]
fn the_vanilla_blocks_start_fall_and_land_as_specified() {
    fbk_trg_004_a_state_is_free_when_replaceable_fire_water_or_lava();
    fbk_trg_001_the_default_gravity_blocks_fall_onto_a_free_state();
    start::fbk_spn_001_a_fall_leaves_the_fluid_and_carries_the_dry_state();
    landing::fbk_lnd_001_to_007_the_result_of_a_landing();
    landing::fbk_lnd_005_006_007_the_game_rule_and_the_silence();
    landing::fbk_lnd_005_each_block_with_the_break_flag_sends_the_break_event();
}
