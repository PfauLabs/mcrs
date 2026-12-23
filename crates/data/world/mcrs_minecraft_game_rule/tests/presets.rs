use mcrs_minecraft_game_rule::{
    AnyGameRule, GameRuleCategory, GameRulePreset, GameRuleValues, InvalidGameRuleValue,
    McrsGameRule,
};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_resource::rl;

#[test]
fn test_setters_reject_values_outside_the_rule_type() {
    let mut values = GameRuleValues::default();
    let timing = AnyGameRule::from(McrsGameRule::RedstoneTiming);
    let flag = AnyGameRule::from(McrsGameRule::QuasiConnectivity);
    let height = AnyGameRule::from(GameRule::MaxSnowAccumulationHeight);

    let cases = [
        (timing, 2),
        (flag, -1),
        (flag, 2),
        (height, 9),
        (height, -1),
    ];
    for (rule, value) in cases {
        let before = values.get(rule);
        assert_eq!(
            values.set(rule, value),
            Err(InvalidGameRuleValue { rule, value })
        );
        assert_eq!(
            values.get(rule),
            before,
            "a rejected write must not change {rule:?}"
        );
    }

    assert_eq!(values.set(timing, 1), Ok(()));
    assert_eq!(values.get(timing), 1);
    assert_eq!(values.set(height, 8), Ok(()));
    assert_eq!(values.get(height), 8);
}

#[test]
fn test_game_rule_values_preset_and_independent_mutation() {
    let mut values = GameRuleValues::from_preset(GameRulePreset::Java);

    assert!(values.is_on(AnyGameRule::from(McrsGameRule::QuasiConnectivity)));
    assert!(!values.is_on(AnyGameRule::from(McrsGameRule::SnowLayerGravity)));

    values
        .set(AnyGameRule::from(McrsGameRule::SnowLayerGravity), 1)
        .unwrap();
    assert!(values.is_on(AnyGameRule::from(McrsGameRule::SnowLayerGravity)));
    assert!(values.is_on(AnyGameRule::from(McrsGameRule::QuasiConnectivity)));
    assert!(!values.is_on(AnyGameRule::from(McrsGameRule::PistonPushBlockEntities)));

    values.apply_preset(GameRulePreset::Bedrock);
    assert!(!values.is_on(AnyGameRule::from(McrsGameRule::QuasiConnectivity)));
    assert!(values.is_on(AnyGameRule::from(McrsGameRule::PistonPushBlockEntities)));
    assert!(values.is_on(AnyGameRule::from(McrsGameRule::SnowLayerGravity)));
}

#[test]
fn test_any_game_rule_from_location() {
    let vanilla_loc = rl!("minecraft:random_tick_speed");
    let any_vanilla = AnyGameRule::from_location(&vanilla_loc).expect("must parse vanilla rule");
    assert_eq!(any_vanilla, AnyGameRule::Vanilla(GameRule::RandomTickSpeed));
    assert_eq!(any_vanilla.definition().category, GameRuleCategory::Updates);

    let mcrs_loc = rl!("mcrs:piston_push_block_entities");
    let any_mcrs = AnyGameRule::from_location(&mcrs_loc).expect("must parse mcrs rule");
    assert_eq!(
        any_mcrs,
        AnyGameRule::Mcrs(McrsGameRule::PistonPushBlockEntities)
    );
    assert_eq!(any_mcrs.definition().category, GameRuleCategory::Updates);
}
