use mcrs_minecraft_enchantment_file::EnchantmentEffects;
use mcrs_minecraft_nbt_serde::{from_tag, to_nbt_tag};
use mcrs_minecraft_registries::Named;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Read {
    Accepted,
    Refused,
}

const CASES: &[(&str, Read)] = &[
    (
        r#"{"minecraft:damage_protection":[{"effect":{"type":"add","value":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:smash_damage_per_fallen_block":[{"effect":{"type":"add","value":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:armor_effectiveness":[{"effect":{"type":"add","value":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:item_damage":[{"effect":{"type":"add","value":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:ammo_use":[{"effect":{"type":"add","value":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:projectile_piercing":[{"effect":{"type":"add","value":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:projectile_spread":[{"effect":{"type":"add","value":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:projectile_count":[{"effect":{"type":"add","value":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:trident_return_acceleration":[{"effect":{"type":"add","value":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:fishing_time_reduction":[{"effect":{"type":"add","value":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:fishing_luck_bonus":[{"effect":{"type":"add","value":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:block_experience":[{"effect":{"type":"add","value":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:mob_experience":[{"effect":{"type":"add","value":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:repair_with_xp":[{"effect":{"type":"add","value":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:post_piercing_attack":[{"effect":{"type":"ignite","duration":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:hit_block":[{"effect":{"type":"ignite","duration":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:tick":[{"effect":{"type":"ignite","duration":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:projectile_spawned":[{"effect":{"type":"ignite","duration":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:damage_immunity":[{"effect":{}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:location_changed":[{"effect":{"type":"all_of","effects":[{"type":"attribute","id":"a:b","attribute":"armor","amount":1,"operation":"add_value"}]}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:crossbow_charge_time":{"type":"add","value":1}}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:crossbow_charging_sounds":[{},{"start":"item.crossbow.loading_start"}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:trident_sound":["item.trident.riptide_1"]}"#,
        Read::Accepted,
    ),
    (r#"{"minecraft:prevent_equipment_drop":{}}"#, Read::Accepted),
    (
        r#"{"minecraft:prevent_armor_change":{"unknown":1}}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:trident_spin_attack_strength":{"type":"add","value":1}}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:crossbow_charge_time":{"type":"all_of","effects":[]}}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:crossbow_charge_time":{"type":"set","value":1}}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:crossbow_charge_time":{"type":"multiply","factor":1}}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:crossbow_charge_time":{"type":"remove_binomial","chance":1}}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:crossbow_charge_time":{"type":"exponential","base":2,"exponent":1}}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:tick":[{"effect":{"type":"all_of","effects":[]}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:tick":[{"effect":{"type":"change_item_damage","amount":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:tick":[{"effect":{"type":"damage_entity","damage_type":"thorns","min_damage":1,"max_damage":5}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:tick":[{"effect":{"type":"explode","radius":1,"block_interaction":"tnt","block_particles":[{"data":{"particle":{"type":"poof"}},"weight":1}],"sound":"item.trident.thunder"}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:tick":[{"effect":{"type":"apply_impulse","direction":[0,0,1],"coordinate_scale":[1,0,1],"magnitude":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:tick":[{"effect":{"type":"apply_exhaustion","amount":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:tick":[{"effect":{"type":"play_sound","sound":"item.trident.thunder","volume":1,"pitch":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:tick":[{"effect":{"type":"replace_block","block_state":{"id":"stone"},"offset":[0,-1,0],"trigger_game_event":"block_place"}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:tick":[{"effect":{"type":"replace_disk","block_state":{"id":"stone"},"radius":1,"height":1}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:tick":[{"effect":{"type":"run_function","function":"a:b"}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:tick":[{"effect":{"type":"set_block_properties","properties":{"lit":"true"}}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:tick":[{"effect":{"type":"spawn_particles","particle":{"type":"poof"},"horizontal_position":{"type":"entity_position"},"vertical_position":{"type":"in_bounding_box","scale":0.5},"horizontal_velocity":{},"vertical_velocity":{"movement_scale":1,"base":1}}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:tick":[{"effect":{"type":"summon_entity","entity":"lightning_bolt"}}]}"#,
        Read::Accepted,
    ),
    (r"{}", Read::Accepted),
    (r#"{"minecraft:unknown":[]}"#, Read::Refused),
    (r#"{"minecraft:damage":null}"#, Read::Refused),
    (r#"{"minecraft:prevent_armor_change":null}"#, Read::Refused),
    (r#"{"minecraft:prevent_armor_change":1}"#, Read::Refused),
    (
        r#"{"minecraft:damage":[{"effect":{"type":"ignite","duration":1}}]}"#,
        Read::Refused,
    ),
    (
        r#"{"minecraft:tick":[{"effect":{"type":"add","value":1}}]}"#,
        Read::Refused,
    ),
    (
        r#"{"minecraft:tick":[{"effect":{"type":"attribute","id":"a:b","attribute":"armor","amount":1,"operation":"add_value"}}]}"#,
        Read::Refused,
    ),
    (
        r#"{"minecraft:damage":[{"effect":{"type":"add","value":1,"unknown":1},"unknown":1}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:damage":[{"effect":{"type":"add","value":1},"requirements":{"type":"killed_by_player"}}]}"#,
        Read::Accepted,
    ),
    (
        r#"{"minecraft:damage":[{"effect":{"type":"add","value":1},"requirements":"a:b"}]}"#,
        Read::Refused,
    ),
    (r#"{"minecraft:damage":[{}]}"#, Read::Refused),
    (
        r#"{"minecraft:post_attack":[{"enchanted":"attacker","effect":{"type":"ignite","duration":1}}]}"#,
        Read::Refused,
    ),
    (
        r#"{"minecraft:equipment_drops":[{"enchanted":"damaging_entity","effect":{"type":"add","value":1}}]}"#,
        Read::Refused,
    ),
    (
        r#"{"minecraft:crossbow_charge_time":{"type":"clamped","value":1,"min":1,"max":1}}"#,
        Read::Refused,
    ),
    (
        r#"{"minecraft:crossbow_charge_time":{"type":"add","value":{"type":"clamped","value":1,"min":2,"max":1}}}"#,
        Read::Refused,
    ),
    (
        r#"{"minecraft:tick":[{"effect":{"type":"play_sound","sound":"item.trident.thunder","volume":11,"pitch":1}}]}"#,
        Read::Refused,
    ),
    (
        r#"{"minecraft:tick":[{"effect":{"type":"play_sound","sound":"item.trident.thunder","volume":1,"pitch":{"type":"uniform","min_inclusive":1,"max_exclusive":3}}}]}"#,
        Read::Refused,
    ),
    (
        r#"{"minecraft:tick":[{"effect":{"type":"explode","radius":1,"block_interaction":"tnt","block_particles":[{"data":{"particle":{"type":"poof"}},"weight":2147483647},{"data":{"particle":{"type":"poof"}},"weight":1}]}}]}"#,
        Read::Refused,
    ),
    (
        r#"{"minecraft:tick":[{"effect":{"type":"spawn_particles","particle":{"type":"poof"},"horizontal_position":{"type":"entity_position","scale":2},"vertical_position":{"type":"entity_position"},"horizontal_velocity":{},"vertical_velocity":{}}}]}"#,
        Read::Refused,
    ),
];

#[test]
fn each_form_of_the_effects_is_accepted_or_refused() {
    for &(json, expected) in CASES {
        let read = serde_json::from_str::<EnchantmentEffects<Named>>(json);
        match (read, expected) {
            (Ok(effects), Read::Accepted) => {
                let tag = to_nbt_tag(&effects).unwrap_or_else(|error| panic!("{json}: {error}"));
                let back: EnchantmentEffects<Named> =
                    from_tag(tag).unwrap_or_else(|error| panic!("{json}: {error}"));
                assert_eq!(back, effects, "{json}");
            }
            (Err(_), Read::Refused) => {}
            (read, expected) => panic!("{json}: expected {expected:?}, read {read:?}"),
        }
    }
}
