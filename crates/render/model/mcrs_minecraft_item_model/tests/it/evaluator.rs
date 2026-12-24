use std::sync::LazyLock;

use mcrs_minecraft_codec::RgbInt;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_model::item_model_asset::{
    ClientItem, CompassTarget, ConditionProperty, DisplayContext, RangeProperty, SelectSwitch,
    TimeSource, TintSource, UnbakedItemModel,
};
use mcrs_minecraft_item_model::item_model_bake::BakedNode;
use mcrs_minecraft_item_model::item_model_context::{
    CompassTargetPos, HolderContext, ItemModelContext, NeedleFilter, TickingState, mod_pos,
};
use mcrs_minecraft_item_model::item_model_eval::Evaluator;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::Damage;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::UndecodedWireValue;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_registry_fixtures::test_item_table;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_set::colormap::{Colormap, ColormapKind};
use mcrs_minecraft_resource_set::resource_set::ResourceSet;

use crate::wire_value::argb;
use crate::wire_value::with_wire;

static TABLE: LazyLock<ItemTable> = LazyLock::new(test_item_table);

static GRASS: LazyLock<Colormap> = LazyLock::new(|| {
    let mut failures = Vec::new();
    let colormap = Colormap::load(
        ResourceSet::corpus().unwrap(),
        ColormapKind::Grass,
        &mut failures,
    );
    assert_eq!(failures, []);
    colormap
});

fn stack(path: &str, count: u8) -> ItemStack {
    let name = format!("minecraft:{path}");
    let kind = Kind(
        TABLE
            .id(NameTable::Item, ResourceLocation::read(&name).unwrap())
            .unwrap(),
    );
    ItemStack::new(kind, Count::new(count).unwrap())
}

fn eval(stack: &ItemStack) -> Evaluator<'_> {
    Evaluator {
        stack: StackWithTable::new(stack, &*TABLE),
        registries: None,
        links: None,
        grass_colormap: Some(&GRASS),
        context: ItemModelContext::new(DisplayContext::Gui),
    }
}

#[test]
fn corpus_stacks_evaluate_against_the_item_table() {
    damage_and_count_ranges_follow_the_stack();
    has_component_distinguishes_prototype_and_patch();
    tints_follow_vanilla_colour_rules();
}

#[test]
fn dynamic_time_compass_dimension_and_range_dispatch_follow_spec() {
    context_dimension_selects_overworld_and_falls_back_elsewhere();
    time_sources_and_wobble_follow_spec();
    needle_filter_holds_at_zero_and_wraps_via_shortest_arc();
    compass_targets_validity_angles_and_seeds_follow_spec();
    range_dispatch_handles_nan_and_threshold_boundaries();
}

fn holder() -> HolderContext<'static> {
    HolderContext {
        position: bevy::math::DVec3::new(0.5, 64.0, 0.5),
        yaw_deg: 0.0,
        spawn: None,
        recovery: None,
        ticking: TickingState::Running,
        sun_angle_turns: 0.0,
        moon_phase_turns: 0.0,
        time_random: 0.0,
        compass_random: 0.0,
        wobbled_daytime: 0.0,
        wobbled_moon_phase: 0.0,
        wobbled_time_random: 0.0,
        wobbled_aim: 0.0,
        wobbled_spin: 0.0,
        seed: 0,
    }
}

fn eval_with<'a>(stack: &'a ItemStack, context: ItemModelContext<'a>) -> Evaluator<'a> {
    Evaluator {
        stack: StackWithTable::new(stack, &*TABLE),
        registries: None,
        links: None,
        grass_colormap: None,
        context,
    }
}

fn lodestone_wire(dimension: &str, x: u8, y: u8, z: u8, tracked: u8) -> Vec<u8> {
    let mut bytes = vec![1, u8::try_from(dimension.len()).unwrap()];
    bytes.extend_from_slice(dimension.as_bytes());
    bytes.extend_from_slice(&[x, y, z, tracked]);
    bytes
}

fn context_dimension_selects_overworld_and_falls_back_elsewhere() {
    let switch_json = r#"{
        "type": "minecraft:select",
        "property": "minecraft:context_dimension",
        "cases": [
            { "when": "minecraft:overworld", "model": { "type": "minecraft:empty" } }
        ],
        "fallback": { "type": "minecraft:empty" }
    }"#;
    let model: UnbakedItemModel = serde_json::from_str(switch_json).unwrap();
    let UnbakedItemModel::Select { switch, .. } = &model else {
        panic!("expected select");
    };
    let clock = stack("clock", 1);
    let results: Vec<Option<usize>> = [
        None,
        Some("minecraft:overworld"),
        Some("minecraft:the_nether"),
        Some("minecraft:the_end"),
        Some("mcrs:custom"),
    ]
    .into_iter()
    .map(|dim| {
        let context = match dim {
            Some(dim) => ItemModelContext::with_dimension(
                DisplayContext::Gui,
                Some(ResourceLocation::read(dim).unwrap()),
            ),
            None => ItemModelContext::new(DisplayContext::Gui),
        };
        eval_with(&clock, context).select(switch)
    })
    .collect();
    assert_eq!(results, vec![None, Some(0), None, None, None]);

    let preview_overworld = eval_with(
        &clock,
        ItemModelContext::with_dimension(
            DisplayContext::Gui,
            Some(ResourceLocation::read("minecraft:overworld").unwrap()),
        ),
    );
    assert_eq!(preview_overworld.select(switch), Some(0));
    assert_eq!(
        preview_overworld.range(&RangeProperty::Time {
            wobble: false,
            source: TimeSource::Daytime,
        }),
        0.0
    );
    assert_eq!(
        preview_overworld.range(&RangeProperty::Compass {
            wobble: false,
            target: CompassTarget::Spawn,
        }),
        0.0
    );

    let clock_bytes = ResourceSet::corpus()
        .unwrap()
        .entries("items", "json")
        .find(|(id, _)| id == "minecraft:clock")
        .unwrap()
        .1;
    let clock_item_json = ClientItem::parse(clock_bytes).unwrap().model;
    let UnbakedItemModel::Select {
        switch: SelectSwitch::ContextDimension { cases },
        ..
    } = &clock_item_json
    else {
        panic!("clock.json must select on context_dimension");
    };
    assert_eq!(cases.len(), 1);
    assert_eq!(
        cases[0].when[0].location(),
        ResourceLocation::read("minecraft:overworld").unwrap()
    );
}

fn time_sources_and_wobble_follow_spec() {
    let clock = stack("clock", 1);
    let overworld = ResourceLocation::read("minecraft:overworld").unwrap();
    let absent = eval_with(&clock, ItemModelContext::new(DisplayContext::Gui));
    for (source, wobble) in [
        (TimeSource::Daytime, false),
        (TimeSource::Daytime, true),
        (TimeSource::MoonPhase, false),
        (TimeSource::MoonPhase, true),
        (TimeSource::Random, false),
        (TimeSource::Random, true),
    ] {
        assert_eq!(absent.range(&RangeProperty::Time { wobble, source }), 0.0);
    }

    let mut h = holder();
    for (sun, wobbled_sun) in [(0.0, 0.02), (0.25, 0.22), (0.5, 0.47), (0.75, 0.71)] {
        h.sun_angle_turns = sun;
        h.wobbled_daytime = wobbled_sun;
        let e = eval_with(
            &clock,
            ItemModelContext::with_holder(DisplayContext::Gui, overworld, h),
        );
        assert_eq!(
            e.range(&RangeProperty::Time {
                wobble: false,
                source: TimeSource::Daytime,
            }),
            sun
        );
        assert_eq!(
            e.range(&RangeProperty::Time {
                wobble: true,
                source: TimeSource::Daytime,
            }),
            wobbled_sun
        );
    }

    let phases: Vec<f32> = (0..8)
        .map(|phase| {
            h.moon_phase_turns = (phase as f32) / 8.0;
            eval_with(
                &clock,
                ItemModelContext::with_holder(DisplayContext::Gui, overworld, h),
            )
            .range(&RangeProperty::Time {
                wobble: false,
                source: TimeSource::MoonPhase,
            })
        })
        .collect();
    assert_eq!(phases, [0.0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875]);

    h.time_random = 0.625;
    h.wobbled_time_random = 0.375;
    let e = eval_with(
        &clock,
        ItemModelContext::with_holder(DisplayContext::Gui, overworld, h),
    );
    assert_eq!(
        [
            e.range(&RangeProperty::Time {
                wobble: false,
                source: TimeSource::Random,
            }),
            e.range(&RangeProperty::Time {
                wobble: true,
                source: TimeSource::Random,
            }),
        ],
        [0.625, 0.375]
    );
}

fn needle_filter_holds_at_zero_and_wraps_via_shortest_arc() {
    let mut filter = NeedleFilter::default();
    assert_eq!(filter.step(0, 0.5, 0.9), 0.0);
    assert_eq!(filter.step(0, 0.8, 0.9), 0.0);

    let first = filter.step(1, 0.4, 0.9);
    assert!((first - 0.036).abs() < 1e-6);
    assert_eq!(filter.step(1, 0.9, 0.9), first);

    let backward = filter.step(0, 0.4, 0.9);
    assert_ne!(backward, first);

    let mut wrap = NeedleFilter::default();
    wrap.step(1, 0.95, 0.8);
    for tick in 2..=80 {
        wrap.step(tick, 0.95, 0.8);
    }
    let before_wrap = wrap.value();
    assert!((before_wrap - 0.95).abs() < 0.01);
    let after_wrap = wrap.step(81, 0.05, 0.8);
    let moved = mod_pos(after_wrap - before_wrap + 0.5, 1.0) - 0.5;
    assert!(moved > 0.0 && moved < 0.05);
}

fn compass_targets_validity_angles_and_seeds_follow_spec() {
    compass_angles_and_wobble_follow_spec();
    compass_lodestone_recovery_and_seed_follow_spec();
}

fn compass_angles_and_wobble_follow_spec() {
    let overworld = ResourceLocation::read("minecraft:overworld").unwrap();
    let plain = stack("compass", 1);

    let absent = eval_with(&plain, ItemModelContext::new(DisplayContext::Gui));
    for target in [
        CompassTarget::Spawn,
        CompassTarget::Lodestone,
        CompassTarget::Recovery,
        CompassTarget::None,
    ] {
        assert_eq!(
            absent.range(&RangeProperty::Compass {
                wobble: false,
                target,
            }),
            0.0
        );
    }

    let mut h = holder();
    h.spawn = Some(CompassTargetPos {
        dimension: overworld,
        pos: [0, 64, 10],
    });
    h.time_random = 0.75;
    h.compass_random = 0.25;
    h.wobbled_spin = 0.375;

    let cardinal: Vec<f32> = [0.0, -90.0, 180.0, 90.0]
        .into_iter()
        .map(|yaw| {
            h.yaw_deg = yaw;
            eval_with(
                &plain,
                ItemModelContext::with_holder(DisplayContext::Gui, overworld, h),
            )
            .range(&RangeProperty::Compass {
                wobble: false,
                target: CompassTarget::Spawn,
            })
        })
        .collect();
    assert_eq!(cardinal, [0.0, 0.25, 0.5, 0.75]);

    h.yaw_deg = 0.0;
    h.wobbled_aim = 0.1;
    let wobbled_running = eval_with(
        &plain,
        ItemModelContext::with_holder(DisplayContext::Gui, overworld, h),
    )
    .range(&RangeProperty::Compass {
        wobble: true,
        target: CompassTarget::Spawn,
    });
    assert!((wobbled_running - 0.35).abs() < 1e-6);

    h.ticking = TickingState::Frozen;
    assert_eq!(
        eval_with(
            &plain,
            ItemModelContext::with_holder(DisplayContext::Gui, overworld, h)
        )
        .range(&RangeProperty::Compass {
            wobble: true,
            target: CompassTarget::Spawn,
        }),
        0.0
    );

    h.ticking = TickingState::Running;
    h.position = bevy::math::DVec3::new(0.5, 64.5, 10.5);
    assert_eq!(
        eval_with(
            &plain,
            ItemModelContext::with_holder(DisplayContext::Gui, overworld, h)
        )
        .range(&RangeProperty::Compass {
            wobble: false,
            target: CompassTarget::Spawn,
        }),
        0.25
    );
    h.position = bevy::math::DVec3::new(0.5, 66.5, 10.5);
    assert_eq!(
        eval_with(
            &plain,
            ItemModelContext::with_holder(DisplayContext::Gui, overworld, h)
        )
        .range(&RangeProperty::Compass {
            wobble: false,
            target: CompassTarget::Spawn,
        }),
        0.75
    );
}

fn compass_lodestone_recovery_and_seed_follow_spec() {
    let overworld = ResourceLocation::read("minecraft:overworld").unwrap();
    let nether = ResourceLocation::read("minecraft:the_nether").unwrap();
    let plain = stack("compass", 1);
    let mut h = holder();
    h.time_random = 0.75;
    h.compass_random = 0.25;
    h.wobbled_spin = 0.375;
    h.spawn = Some(CompassTargetPos {
        dimension: nether,
        pos: [0, 64, 10],
    });
    h.seed = 0;
    let spin_a = eval_with(
        &plain,
        ItemModelContext::with_holder(DisplayContext::Gui, overworld, h),
    )
    .range(&RangeProperty::Compass {
        wobble: true,
        target: CompassTarget::Spawn,
    });
    h.seed = 1;
    let spin_b = eval_with(
        &plain,
        ItemModelContext::with_holder(DisplayContext::Gui, overworld, h),
    )
    .range(&RangeProperty::Compass {
        wobble: true,
        target: CompassTarget::Spawn,
    });
    let expected_offset = (1_i32.wrapping_mul(1_327_217_883) as f32) / 2_147_483_648.0;
    assert_eq!(spin_a, 0.375);
    assert!((spin_b - mod_pos(0.375 + expected_offset, 1.0)).abs() < 1e-6);

    h.seed = 0;
    assert_eq!(
        eval_with(
            &plain,
            ItemModelContext::with_holder(DisplayContext::Gui, overworld, h)
        )
        .range(&RangeProperty::Compass {
            wobble: false,
            target: CompassTarget::None,
        }),
        0.25
    );
    compass_lodestone_and_recovery_follow_spec(overworld, nether, h);
}

fn compass_lodestone_and_recovery_follow_spec<'a>(
    overworld: ResourceLocation<'a>,
    nether: ResourceLocation<'a>,
    mut h: HolderContext<'a>,
) {
    let plain = stack("compass", 1);

    let tracked_false_with_target = with_wire(
        stack("compass", 1),
        DataComponentType::LodestoneTracker,
        &lodestone_wire("minecraft:overworld", 0, 64, 10, 0),
        &TABLE,
    );
    let tracked_false_no_target = with_wire(
        stack("compass", 1),
        DataComponentType::LodestoneTracker,
        &[0, 0],
        &TABLE,
    );
    let wrong_dim_lodestone = with_wire(
        stack("compass", 1),
        DataComponentType::LodestoneTracker,
        &lodestone_wire("minecraft:the_nether", 0, 64, 10, 1),
        &TABLE,
    );
    let lodestone_results: Vec<f32> = [
        &plain,
        &tracked_false_no_target,
        &wrong_dim_lodestone,
        &tracked_false_with_target,
    ]
    .into_iter()
    .map(|item| {
        eval_with(
            item,
            ItemModelContext::with_holder(DisplayContext::Gui, overworld, h),
        )
        .range(&RangeProperty::Compass {
            wobble: false,
            target: CompassTarget::Lodestone,
        })
    })
    .collect();
    assert_eq!(lodestone_results, [0.25, 0.25, 0.25, 0.0]);

    let recovery_item = stack("recovery_compass", 1);
    let recovery_results: Vec<f32> = [
        None,
        Some(CompassTargetPos {
            dimension: nether,
            pos: [0, 64, 10],
        }),
        Some(CompassTargetPos {
            dimension: overworld,
            pos: [0, 64, 10],
        }),
    ]
    .into_iter()
    .map(|recovery| {
        h.recovery = recovery;
        eval_with(
            &recovery_item,
            ItemModelContext::with_holder(DisplayContext::Gui, overworld, h),
        )
        .range(&RangeProperty::Compass {
            wobble: false,
            target: CompassTarget::Recovery,
        })
    })
    .collect();
    assert_eq!(recovery_results, [0.25, 0.25, 0.0]);
}

fn range_dispatch_handles_nan_and_threshold_boundaries() {
    let thresholds = [0.0_f32, 0.5, 1.5, 63.5];
    assert_eq!(BakedNode::range_index(&thresholds, f32::NAN), None);
    assert_eq!(BakedNode::range_index(&thresholds, -0.1), None);
    assert_eq!(BakedNode::range_index(&thresholds, 0.0), Some(0));
    assert_eq!(BakedNode::range_index(&thresholds, 0.49), Some(0));
    assert_eq!(BakedNode::range_index(&thresholds, 0.5), Some(1));
    assert_eq!(BakedNode::range_index(&thresholds, 63.5), Some(3));
    assert_eq!(BakedNode::range_index(&[], 1.0), None);
}

fn damage_and_count_ranges_follow_the_stack() {
    let pick = stack("diamond_pickaxe", 1)
        .set_typed(Damage(100), &NoNames, &*TABLE)
        .expect("a value in range");
    let e = eval(&pick);
    assert!((e.range(&RangeProperty::Damage { normalize: true }) - 0.0640615).abs() < 1e-6);
    assert_eq!(e.range(&RangeProperty::Damage { normalize: false }), 100.0);
    assert!(e.condition(&ConditionProperty::Damaged));
    assert!(!e.condition(&ConditionProperty::Broken));
    let pick = stack("diamond_pickaxe", 1)
        .set_typed(Damage(1560), &NoNames, &*TABLE)
        .expect("a value in range");
    assert!(eval(&pick).condition(&ConditionProperty::Broken));
    let stone = stack("stone", 17);
    let e = eval(&stone);
    assert_eq!(e.range(&RangeProperty::Count { normalize: true }), 0.265625);
    assert!(!e.condition(&ConditionProperty::Damaged));
}

fn has_component_distinguishes_prototype_and_patch() {
    let max_stack = |ignore_default| ConditionProperty::HasComponent {
        component: DataComponentType::MaxStackSize,
        ignore_default,
    };
    let dyed = |ignore_default| ConditionProperty::HasComponent {
        component: DataComponentType::DyedColor,
        ignore_default,
    };
    let stone = stack("stone", 1);
    let e = eval(&stone);
    assert!(e.condition(&max_stack(false)));
    assert!(!e.condition(&max_stack(true)));
    assert!(!e.condition(&dyed(false)));
    let mut template = stack("stone", 1).into_template();
    template.put_entry(PatchEntry::Value(UndecodedWireValue::new(
        ComponentType(DataComponentType::DyedColor.id().number()),
        argb(0xFF0000).to_vec(),
    )));
    template.put_entry(PatchEntry::Removal(ComponentType(
        DataComponentType::MaxStackSize.id().number(),
    )));
    let stone = ItemStack::normalize(template, &*TABLE);
    let e = eval(&stone);
    assert!(e.condition(&dyed(false)));
    assert!(e.condition(&dyed(true)));
    assert!(!e.condition(&max_stack(false)));
}

fn tints_follow_vanilla_colour_rules() {
    let mut explosion = vec![0, 3];
    for color in [0x112233, 0x445566, 0x778899] {
        explosion.extend(argb(color));
    }
    explosion.extend([0, 0, 0]);
    let star = with_wire(
        stack("firework_star", 1),
        DataComponentType::FireworkExplosion,
        &explosion,
        &TABLE,
    );
    let plain = stack("firework_star", 1);
    let firework = TintSource::Firework {
        default: RgbInt(-7697782),
    };
    let potion = stack("potion", 1);
    let dyed = with_wire(
        stack("leather_chestplate", 1),
        DataComponentType::DyedColor,
        &argb(0x123456),
        &TABLE,
    );
    assert_eq!(eval(&star).tint(&firework), 0xFF44_5566);
    assert_eq!(eval(&plain).tint(&firework), (-7697782i32) as u32);
    assert_eq!(
        eval(&dyed).tint(&TintSource::Dye { default: RgbInt(0) }),
        0xFF12_3456
    );
    let e = eval(&potion);
    assert_eq!(
        e.tint(&TintSource::Potion {
            default: RgbInt(-13083194)
        }),
        (-13083194i32) as u32
    );
    assert_eq!(
        e.tint(&TintSource::Constant {
            value: RgbInt(0xFF0000)
        }),
        0xFFFF_0000
    );
    assert_eq!(
        e.tint(&TintSource::Dye {
            default: RgbInt(0x123456)
        }),
        0x0012_3456
    );
    let grass = e.tint(&TintSource::Grass {
        temperature: 0.5,
        downfall: 1.0,
    });
    assert_eq!(grass, 0xFF7C_BD6B, "{grass:#x}");
}
