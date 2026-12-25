use mcrs_minecraft_block_break::Miner;
use mcrs_minecraft_block_break::rate;

use crate::EMPTY_HAND;
use crate::STONE;
use crate::WOODEN_PICKAXE;

#[test]
fn brk_prg_002_water_and_a_clear_ground_flag_slow_the_rate() {
    struct Case {
        name: &'static str,
        miner: Miner,
        rate: f32,
        half_last_digit: f32,
    }
    let cases = [
        Case {
            name: "no factor",
            miner: WOODEN_PICKAXE,
            rate: 0.0444,
            half_last_digit: 0.000_05,
        },
        Case {
            name: "on-ground flag clear",
            miner: Miner {
                on_ground: false,
                ..WOODEN_PICKAXE
            },
            rate: 0.008_89,
            half_last_digit: 0.000_005,
        },
        Case {
            name: "eyes in water",
            miner: Miner {
                eyes_in_water: true,
                ..WOODEN_PICKAXE
            },
            rate: 0.008_89,
            half_last_digit: 0.000_005,
        },
    ];
    for case in cases {
        let got = rate(STONE, &case.miner);
        assert!(
            (got - case.rate).abs() < case.half_last_digit,
            "{}: the rate {got} does not round to the captured {}",
            case.name,
            case.rate
        );
    }
}

#[test]
fn brk_srv_002_a_hardness_of_zero_breaks_on_the_start_with_each_item() {
    let miners = [
        EMPTY_HAND,
        Miner {
            on_ground: false,
            eyes_in_water: true,
            ..EMPTY_HAND
        },
        Miner {
            item_speed: 0.0,
            ..EMPTY_HAND
        },
    ];
    for miner in miners {
        let got = rate(0.0, &miner);
        assert!(got >= 1.0, "{miner:?}: the rate {got} starts a dig");
    }
}

#[test]
fn cbk_srv_003_attributes_effects_and_invalid_inputs_follow_the_rate_order() {
    struct Case {
        name: &'static str,
        hardness: f32,
        miner: Miner,
        expected: f32,
    }
    let cases = [
        Case {
            name: "efficiency ignored when item_speed is 1.0",
            hardness: 1.5,
            miner: Miner {
                mining_efficiency: 26.0,
                ..EMPTY_HAND
            },
            expected: 1.0 / 1.5 / 100.0,
        },
        Case {
            name: "efficiency added when item_speed exceeds 1.0",
            hardness: 1.5,
            miner: Miner {
                mining_efficiency: 5.0,
                ..WOODEN_PICKAXE
            },
            expected: 7.0 / 1.5 / 30.0,
        },
        Case {
            name: "block_break_speed and submerged_mining_speed attributes apply",
            hardness: 1.5,
            miner: Miner {
                block_break_speed: 2.5,
                submerged_mining_speed: 0.5,
                eyes_in_water: true,
                on_ground: false,
                ..WOODEN_PICKAXE
            },
            expected: (2.0 * 2.5 * 0.5 / 5.0) / 1.5 / 30.0,
        },
        Case {
            name: "NaN hardness gives zero",
            hardness: f32::NAN,
            miner: WOODEN_PICKAXE,
            expected: 0.0,
        },
        Case {
            name: "negative hardness gives zero",
            hardness: -2.0,
            miner: WOODEN_PICKAXE,
            expected: 0.0,
        },
        Case {
            name: "negative speed gives zero",
            hardness: 1.5,
            miner: Miner {
                block_break_speed: -1.0,
                ..WOODEN_PICKAXE
            },
            expected: 0.0,
        },
        Case {
            name: "infinite speed breaks instantly",
            hardness: 1.5,
            miner: Miner {
                block_break_speed: f32::INFINITY,
                ..WOODEN_PICKAXE
            },
            expected: 1.0,
        },
    ];
    for case in cases {
        let got = rate(case.hardness, &case.miner);
        assert!(
            (got - case.expected).abs() < 1.0e-6,
            "{}: got {got}, expected {}",
            case.name,
            case.expected
        );
    }
}
