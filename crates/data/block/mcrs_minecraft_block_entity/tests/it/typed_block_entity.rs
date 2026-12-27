use std::collections::BTreeMap;

use mcrs_minecraft_codec::Holder;
use mcrs_minecraft_game_registries::banner_pattern::BannerPattern;
use mcrs_minecraft_item::DyeColor;
use mcrs_minecraft_nbt::Nbt;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::{from_tag, to_nbt_compound};
use mcrs_minecraft_resource::rl;
use mcrs_voxel::BlockPos;

use mcrs_minecraft_block_entity::{
    BannerLayer, BeeOccupant, ContainerData, EndGatewayData, FurnaceData, HopperData, JigsawFront,
    Joint, NoLootTable, SavedBlockEntity, SavedItem, SignText, Text, TypedBlockEntity, Uuid,
    VaultConfig,
};

const POS: BlockPos = BlockPos::new(1, -2, 3);

fn looted(loot: &str) -> ContainerData {
    ContainerData {
        items: Vec::new(),
        ..container(Some(loot))
    }
}

fn container(loot: Option<&str>) -> ContainerData {
    ContainerData {
        x: 1,
        y: -2,
        z: 3,
        loot_table: loot.map(str::to_owned),
        loot_table_seed: 0,
        items: vec![bread()],
        custom_name: Some(Text::Plain("box".to_owned())),
        lock: Some(lock()),
        components: None,
    }
}

fn lock() -> NbtTag {
    let mut lock = NbtCompound::new();
    lock.put_string("items", "minecraft:tripwire_hook".to_owned());
    NbtTag::Compound(lock)
}

fn bread() -> NbtCompound {
    let mut item = NbtCompound::new();
    item.put_byte("Slot", 4);
    item.put_string("id", "minecraft:bread".to_owned());
    item.put_int("count", 2);
    item
}

fn furnace() -> FurnaceData {
    FurnaceData {
        x: 1,
        y: -2,
        z: 3,
        cooking_time_spent: 3,
        cooking_total_time: 200,
        lit_time_remaining: 0,
        lit_total_time: 0,
        speed_multiplier: 1.0,
        items: Vec::new(),
        recipes_used: BTreeMap::from([("minecraft:iron_ingot".to_owned(), 2)]),
        custom_name: None,
        lock: Some(lock()),
        components: None,
    }
}

fn sign_text(text: &str) -> SignText {
    SignText {
        messages: Box::new([text, "", "", ""].map(|line| Text::Plain(line.to_owned()))),
        filtered_messages: None,
        color: DyeColor::Black,
        has_glowing_text: false,
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "lists one block entity of every kind with its own field values"
)]
fn one_of_each() -> Vec<TypedBlockEntity> {
    use TypedBlockEntity::*;
    let mut sherds = NbtCompound::new();
    sherds.put_string("back", "minecraft:brick".to_owned());
    let mut profile = NbtCompound::new();
    profile.put_string("name", "Steve".to_owned());
    vec![
        Beehive {
            x: 1,
            y: -2,
            z: 3,
            bees: vec![BeeOccupant::bee(5)],
        },
        Chest(looted("minecraft:chests/village/village_toolsmith")),
        TrappedChest(looted("minecraft:chests/woodland_mansion")),
        EnderChest {
            x: 1,
            y: -2,
            z: 3,
            components: None,
        },
        Barrel(container(None)),
        Dispenser(container(None)),
        Hopper(HopperData {
            container: container(None),
            transfer_cooldown: 8,
        }),
        Furnace(furnace()),
        BlastFurnace(furnace()),
        Smoker(furnace()),
        BrewingStand {
            x: 1,
            y: -2,
            z: 3,
            brew_time: 0,
            total_brew_time: 400,
            items: Vec::new(),
            fuel: 0,
            total_fuel: 20,
            speed_multiplier: 1.0,
            custom_name: None,
            lock: Some(lock()),
            components: None,
        },
        Campfire {
            x: 1,
            y: -2,
            z: 3,
            items: Vec::new(),
            cooking_times: [0, 1, 2, 3],
            cooking_total_times: [600; 4],
            components: None,
        },
        Comparator {
            x: 1,
            y: -2,
            z: 3,
            output_signal: 7,
            components: None,
        },
        Bell {
            x: 1,
            y: -2,
            z: 3,
            components: None,
        },
        CopperGolemStatue {
            x: 1,
            y: -2,
            z: 3,
            components: None,
        },
        Lectern {
            x: 1,
            y: -2,
            z: 3,
            book: Some(SavedItem {
                id: "minecraft:written_book".to_owned(),
                count: 1,
                components: None,
            }),
            page: Some(2),
            components: None,
        },
        Jigsaw {
            x: 1,
            y: -2,
            z: 3,
            name: "minecraft:empty".to_owned(),
            target: "minecraft:empty".to_owned(),
            pool: "minecraft:empty".to_owned(),
            final_state: "minecraft:netherrack".to_owned(),
            joint: Some(Joint::Aligned),
            placement_priority: 0,
            selection_priority: 0,
            components: None,
        },
        CreakingHeart {
            x: 1,
            y: -2,
            z: 3,
            creaking: Some(Uuid([1, 2, 3, 4])),
            components: None,
        },
        DecoratedPot {
            x: 1,
            y: -2,
            z: 3,
            sherds: Some(sherds),
            loot_table: Some("minecraft:archaeology/trail_ruins_common".to_owned()),
            loot_table_seed: 9,
            item: None,
            components: None,
        },
        BrushableBlock {
            x: 1,
            y: -2,
            z: 3,
            loot_table: Some("minecraft:archaeology/desert_well".to_owned()),
            loot_table_seed: -5,
            item: None,
            components: None,
        },
        Banner {
            x: 1,
            y: -2,
            z: 3,
            patterns: vec![
                BannerLayer {
                    pattern: Holder::Reference(rl!("minecraft:rhombus").into()),
                    color: DyeColor::Cyan,
                },
                BannerLayer {
                    pattern: Holder::Inline(Box::new(BannerPattern {
                        asset_id: rl!("mcrs:x").into(),
                        translation_key: "block.mcrs.banner.x".to_owned(),
                    })),
                    color: DyeColor::LightBlue,
                },
            ],
            custom_name: None,
            components: None,
        },
        Sign {
            x: 1,
            y: -2,
            z: 3,
            front_text: sign_text("hello"),
            back_text: sign_text(""),
            is_waxed: true,
            allow_op_features: false,
            components: None,
        },
        Skull {
            x: 1,
            y: -2,
            z: 3,
            profile: Some(NbtTag::Compound(profile)),
            note_block_sound: None,
            custom_name: None,
            components: None,
        },
        SculkSensor {
            x: 1,
            y: -2,
            z: 3,
            last_vibration_frequency: 0,
            listener: fresh_listener(),
            components: None,
        },
        TypedBlockEntity::mob_spawner(POS, "minecraft:zombie"),
        TrialSpawner {
            x: 1,
            y: -2,
            z: 3,
            normal_config: Some(NbtTag::String("minecraft:trial_chamber/breeze".to_owned())),
            ominous_config: None,
            target_cooldown_length: None,
            required_player_range: None,
            registered_players: vec![Uuid([5, 6, 7, 8])],
            current_mobs: Vec::new(),
            cooldown_ends_at: 0,
            next_mob_spawns_at: 0,
            total_mobs_spawned: 0,
            spawn_data: None,
            ejecting_loot_table: None,
            components: None,
        },
        Vault {
            x: 1,
            y: -2,
            z: 3,
            config: VaultConfig::default(),
            shared_data: NbtCompound::new(),
            server_data: NbtCompound::new(),
            components: None,
        },
        EndGateway(EndGatewayData {
            x: 1,
            y: -2,
            z: 3,
            age: 4,
            exit_portal: Some([1, 2, 3]),
            exact_teleport: true,
        }),
    ]
}

fn at_pos(compound: &NbtCompound) -> NbtCompound {
    let mut placed = compound.clone();
    for (axis, value) in ["x", "y", "z"].into_iter().zip([POS.x, POS.y, POS.z]) {
        placed.put_int(axis, value);
    }
    placed
}

fn decoded(compound: NbtCompound) -> Option<TypedBlockEntity> {
    let saved = SavedBlockEntity::read(compound, |_| JigsawFront::default()).ok()?;
    TypedBlockEntity::from_compound(saved.saved()).ok()
}

#[test]
fn every_kind_round_trips_and_is_named_by_its_id() {
    let all = one_of_each();
    assert_eq!(all.len(), TypedBlockEntity::KINDS.len());
    for entity in all {
        let compound = to_nbt_compound(&entity).unwrap();
        let id = compound.get_string("id").unwrap();
        assert_eq!(entity.position(), POS);
        assert_eq!(entity.kind().as_static_str(), id);
        assert_eq!(
            TypedBlockEntity::from_compound(&compound).unwrap(),
            entity,
            "{id}"
        );
    }
}

#[test]
fn an_end_gateway_writes_its_exit_portal_as_an_int_array_and_defaults_its_age() {
    let gateway = EndGatewayData {
        x: 1,
        y: -2,
        z: 3,
        age: 4,
        exit_portal: Some([5, 6, 7]),
        exact_teleport: false,
    };
    let written = to_nbt_compound(&TypedBlockEntity::EndGateway(gateway)).unwrap();
    assert_eq!(
        written.get("exit_portal"),
        Some(&NbtTag::IntArray(vec![5, 6, 7]))
    );
    let mut compound = NbtCompound::new();
    compound.put_string("id", "minecraft:end_gateway".to_owned());
    for (axis, value) in [("x", 1), ("y", -2), ("z", 3)] {
        compound.put_int(axis, value);
    }
    let Ok(TypedBlockEntity::EndGateway(read)) = TypedBlockEntity::from_compound(&compound) else {
        panic!("an end gateway");
    };
    assert_eq!((read.age, read.exit_portal), (0, None));
}

#[test]
fn a_sign_without_texts_reads_them_as_blank() {
    let mut compound = NbtCompound::new();
    compound.put_string("id", "minecraft:sign".to_owned());
    for (axis, value) in [("x", 1), ("y", -2), ("z", 3)] {
        compound.put_int(axis, value);
    }
    let Ok(TypedBlockEntity::Sign {
        front_text,
        back_text,
        ..
    }) = TypedBlockEntity::from_compound(&compound)
    else {
        panic!("a sign");
    };
    assert_eq!(front_text, SignText::default());
    assert_eq!(back_text, SignText::default());
}

fn template_chest(with_table: bool) -> NbtCompound {
    let mut nbt = NbtCompound::new();
    nbt.put_string("id", "minecraft:chest".to_owned());
    if with_table {
        nbt.put_string(
            "LootTable",
            "minecraft:chests/village/village_armorer".to_owned(),
        );
    }
    nbt.put_list("Items", Vec::new());
    nbt
}

#[test]
fn items_are_saved_even_when_empty_unless_a_loot_table_stands_for_them() {
    let table = Some("minecraft:chests/simple_dungeon");
    let empty = |loot: Option<&str>| ContainerData {
        items: Vec::new(),
        ..container(loot)
    };
    let hopper = |data: ContainerData| {
        TypedBlockEntity::Hopper(HopperData {
            container: data,
            transfer_cooldown: -1,
        })
    };
    let campfire = TypedBlockEntity::Campfire {
        x: 1,
        y: -2,
        z: 3,
        items: Vec::new(),
        cooking_times: [0; 4],
        cooking_total_times: [0; 4],
        components: None,
    };
    let cases = [
        ("chest", TypedBlockEntity::Chest(empty(None)), true),
        (
            "chest with table",
            TypedBlockEntity::Chest(empty(table)),
            false,
        ),
        ("barrel", TypedBlockEntity::Barrel(empty(None)), true),
        ("hopper", hopper(empty(None)), true),
        ("hopper with table", hopper(empty(table)), false),
        (
            "hopper with table and items",
            hopper(container(table)),
            false,
        ),
        ("campfire", campfire, true),
        ("furnace", TypedBlockEntity::Furnace(furnace()), true),
        (
            "chest with items",
            TypedBlockEntity::Chest(container(table)),
            false,
        ),
    ];
    for (name, entity, has_items) in cases {
        let saved = to_nbt_compound(&entity).unwrap();
        assert_eq!(saved.get("Items").is_some(), has_items, "{name}");
    }
    for (loot, has_seed) in [(None, false), (table, true)] {
        let seeded = ContainerData {
            loot_table_seed: 5,
            ..container(loot)
        };
        let saved = to_nbt_compound(&TypedBlockEntity::Chest(seeded)).unwrap();
        assert_eq!(saved.get("LootTableSeed").is_some(), has_seed, "{loot:?}");
    }
}

#[test]
fn hopper_keeps_array_tags_through_a_nbt_round_trip() {
    let mut components = NbtCompound::new();
    components.put("ints", NbtTag::IntArray(vec![1, 2]));
    components.put("longs", NbtTag::LongArray(vec![3]));
    components.put("bytes", NbtTag::ByteArray(vec![4u8].into()));
    let hopper = HopperData {
        container: ContainerData {
            components: Some(components),
            ..container(None)
        },
        transfer_cooldown: 3,
    };
    let saved = NbtTag::Compound(to_nbt_compound(&hopper).unwrap());
    let loaded: HopperData = from_tag(saved).unwrap();
    let loaded_components = loaded.container.components.as_ref().unwrap();
    assert!(
        matches!(loaded_components.get("ints"), Some(NbtTag::IntArray(_))),
        "{:?}",
        loaded_components.get("ints")
    );
    assert!(matches!(
        loaded_components.get("longs"),
        Some(NbtTag::LongArray(_))
    ));
    assert!(matches!(
        loaded_components.get("bytes"),
        Some(NbtTag::ByteArray(_))
    ));
    assert_eq!(loaded, hopper);
}

#[test]
fn foreign_ids_are_not_entities_and_only_containers_want_a_seed() {
    let mut nbt = NbtCompound::new();
    nbt.put_string("id", "minecraft:structure_block".to_owned());
    assert!(
        SavedBlockEntity::read(nbt.clone(), |_| JigsawFront::default())
            .unwrap()
            .is_opaque()
    );
    assert!(TypedBlockEntity::wants_loot_seed(&template_chest(true)));
    let mut brushable = NbtCompound::new();
    brushable.put_string("id", "minecraft:brushable_block".to_owned());
    assert!(!TypedBlockEntity::wants_loot_seed(&brushable));
    assert!(!TypedBlockEntity::wants_loot_seed(&nbt));
}

#[test]
fn short_timers_load_as_ints_and_save_as_ints() {
    let mut nbt = NbtCompound::new();
    nbt.put_string("id", "minecraft:furnace".to_owned());
    nbt.put_short("cooking_time_spent", 12);
    nbt.put_byte("lit_total_time", 3);
    let entity = decoded(at_pos(&nbt)).unwrap();
    let TypedBlockEntity::Furnace(data) = &entity else {
        panic!("a furnace");
    };
    assert_eq!(data.cooking_time_spent, 12);
    assert_eq!(data.lit_total_time, 3);
    assert_eq!(data.speed_multiplier, 1.0);
    let compound = to_nbt_compound(&entity).unwrap();
    assert_eq!(compound.get("cooking_time_spent"), Some(&NbtTag::Int(12)));
    assert_eq!(compound.get("lit_total_time"), Some(&NbtTag::Int(3)));
    assert_eq!(compound.get("speed_multiplier"), Some(&NbtTag::Float(1.0)));
    assert!(compound.get("RecipesUsed").is_none());
}

#[test]
fn text_collapses_a_bare_literal_and_keeps_a_styled_one() {
    let mut literal = NbtCompound::new();
    literal.put_string("text", "a".to_owned());
    let mut styled = literal.clone();
    styled.put_string("color", "red".to_owned());
    let mut nbt = NbtCompound::new();
    nbt.put_string("id", "minecraft:banner".to_owned());
    nbt.put_component("CustomName", literal);
    let banner = decoded(at_pos(&nbt)).unwrap();
    let TypedBlockEntity::Banner { custom_name, .. } = &banner else {
        panic!("a banner");
    };
    assert_eq!(custom_name, &Some(Text::Plain("a".to_owned())));
    let mut nbt = NbtCompound::new();
    nbt.put_string("id", "minecraft:banner".to_owned());
    nbt.put_component("CustomName", styled.clone());
    let banner = decoded(at_pos(&nbt)).unwrap();
    let TypedBlockEntity::Banner { custom_name, .. } = &banner else {
        panic!("a banner");
    };
    assert_eq!(
        custom_name,
        &Some(Text::Rich(NbtTag::Compound(styled.clone())))
    );
    assert_eq!(
        to_nbt_compound(&banner).unwrap().get("CustomName"),
        Some(&NbtTag::Compound(styled))
    );
}

#[test]
fn defaults_fill_what_a_template_omits() {
    let load = |id: &str| {
        let mut nbt = NbtCompound::new();
        nbt.put_string("id", id.to_owned());
        decoded(at_pos(&nbt)).unwrap()
    };
    let TypedBlockEntity::BrewingStand {
        total_brew_time,
        total_fuel,
        speed_multiplier,
        ..
    } = load("minecraft:brewing_stand")
    else {
        panic!("a brewing stand");
    };
    assert_eq!(
        (total_brew_time, total_fuel, speed_multiplier),
        (400, 20, 1.0)
    );
    let TypedBlockEntity::SculkSensor { listener, .. } = load("minecraft:sculk_sensor") else {
        panic!("a sensor");
    };
    assert_eq!(listener, fresh_listener());
    assert_eq!(
        listener.get_compound("selector").unwrap().get("tick"),
        Some(&NbtTag::Long(-1))
    );
    let vault = load("minecraft:vault");
    let TypedBlockEntity::Vault { config, .. } = &vault else {
        panic!("a vault");
    };
    assert_eq!(config, &VaultConfig::default());
    let saved = to_nbt_compound(&vault).unwrap();
    let config = saved.get_compound("config").unwrap();
    assert!(config.get("loot_table").is_none());
    assert!(config.get("activation_range").is_none());
    assert_eq!(
        config.get_compound("key_item").unwrap().get_string("id"),
        Some("minecraft:trial_key")
    );
    assert_eq!(
        saved.get("shared_data"),
        Some(&NbtTag::Compound(NbtCompound::new()))
    );
    let TypedBlockEntity::Hopper(hopper) = load("minecraft:hopper") else {
        panic!("a hopper");
    };
    assert_eq!(hopper.transfer_cooldown, -1);
    let TypedBlockEntity::MobSpawner {
        delay,
        max_spawn_delay,
        spawn_data,
        ..
    } = load("minecraft:mob_spawner")
    else {
        panic!("a spawner");
    };
    assert_eq!((delay, max_spawn_delay, spawn_data), (20, 800, None));
}

#[test]
fn a_sign_drops_filtered_messages_equal_to_its_messages() {
    let mut front = sign_text("kept");
    front.filtered_messages = Some(front.messages.clone());
    let mut back = sign_text("shown");
    back.filtered_messages = Some(sign_text("hidden").messages);
    let sign = TypedBlockEntity::Sign {
        x: 0,
        y: 0,
        z: 0,
        front_text: front,
        back_text: back.clone(),
        is_waxed: false,
        allow_op_features: false,
        components: None,
    };
    let compound = to_nbt_compound(&sign).unwrap();
    assert_eq!(compound.get("is_waxed"), Some(&NbtTag::Byte(0)));
    assert!(compound.get("allow_op_features").is_none());
    let TypedBlockEntity::Sign {
        front_text,
        back_text,
        ..
    } = decoded(at_pos(&compound)).unwrap()
    else {
        panic!("a sign");
    };
    assert_eq!(front_text, sign_text("kept"));
    assert_eq!(back_text, back);
}

fn fresh_listener() -> NbtCompound {
    let mut selector = NbtCompound::new();
    selector.put_long("tick", -1);
    let mut listener = NbtCompound::new();
    listener.put_component("selector", selector);
    listener.put_int("event_delay", 0);
    listener
}

#[test]
fn a_saved_item_list_is_kept_as_written() {
    let mut item = NbtCompound::new();
    item.put_byte("Slot", 7);
    item.put_string("id", "minecraft:bread".to_owned());
    item.put_int("count", 100);
    item.put_string("unknown", "kept".to_owned());
    let items = NbtTag::List(vec![NbtTag::Compound(item)]);
    let mut chest = NbtCompound::new();
    chest.put_string("id", "minecraft:chest".to_owned());
    for (axis, value) in [("x", 1), ("y", -2), ("z", 3)] {
        chest.put_int(axis, value);
    }
    chest.put("Items", items.clone());
    let read = TypedBlockEntity::from_compound(&chest).unwrap();
    let written = to_nbt_compound(&read).unwrap();
    let only_items = |tag: Option<&NbtTag>| {
        let mut compound = NbtCompound::new();
        compound.put("Items", tag.unwrap().clone());
        Nbt::new(String::new(), compound).write_unnamed().unwrap()
    };
    assert_eq!(
        only_items(written.get("Items")),
        only_items(Some(&items)),
        "the reader keeps the slot first, the unknown key and the count 100"
    );
}

fn with_unknown_keys(tag: &mut NbtTag) {
    match tag {
        NbtTag::Compound(compound) => with_unknown_keys_in(compound),
        NbtTag::List(entries) => entries.iter_mut().for_each(with_unknown_keys),
        _ => {}
    }
}

fn with_unknown_keys_in(compound: &mut NbtCompound) {
    for (_, child) in &mut compound.child_tags {
        with_unknown_keys(child);
    }
    compound.put_int("unmodelled", 7);
}

fn sorted(tag: &NbtTag) -> NbtTag {
    match tag {
        NbtTag::Compound(compound) => {
            let mut children: Vec<_> = compound
                .child_tags
                .iter()
                .map(|(key, child)| (key.clone(), sorted(child)))
                .collect();
            children.sort_by(|a, b| a.0.cmp(&b.0));
            let mut compound = NbtCompound::new();
            compound.child_tags = children;
            NbtTag::Compound(compound)
        }
        NbtTag::List(entries) => NbtTag::List(entries.iter().map(sorted).collect()),
        other => other.clone(),
    }
}

fn assert_same(actual: &NbtCompound, expected: &NbtCompound, id: &str) {
    assert_eq!(
        sorted(&NbtTag::Compound(actual.clone())),
        sorted(&NbtTag::Compound(expected.clone())),
        "{id}"
    );
}

#[test]
fn unknown_keys_of_every_typed_kind_survive_load_save_and_a_move() {
    for entity in one_of_each() {
        let stored = to_nbt_compound(&entity).unwrap();
        let mut input = SavedBlockEntity::read(stored, |_| JigsawFront::default())
            .unwrap()
            .saved()
            .clone();
        with_unknown_keys_in(&mut input);
        let id = input.get_string("id").unwrap().to_owned();
        let mut saved = SavedBlockEntity::read(input.clone(), |_| JigsawFront::default())
            .unwrap_or_else(|refused| refused.kept);
        assert!(!saved.is_opaque(), "{id}");
        assert_same(saved.saved(), &input, &id);

        saved.set_position(BlockPos::new(POS.x + 1, POS.y, POS.z));
        let mut moved = input;
        moved.put_int("x", POS.x + 1);
        assert_same(saved.saved(), &moved, &id);
    }
}

#[test]
fn a_position_of_any_number_type_is_stored_as_ints() {
    for id in ["minecraft:chest", "example:unknown"] {
        for x in [
            NbtTag::Byte(7),
            NbtTag::Short(7),
            NbtTag::Int(7),
            NbtTag::Long(7),
            NbtTag::Double(7.5),
        ] {
            let mut input = NbtCompound::new();
            input.put_string("id", id.to_owned());
            input.put("x", x.clone());
            input.put_short("y", -2);
            input.put_long("z", 3);
            let saved = SavedBlockEntity::read(input, |_| JigsawFront::default()).unwrap();
            assert_eq!(
                saved.position(),
                Some(BlockPos::new(7, -2, 3)),
                "{id} {x:?}"
            );
            assert_eq!(saved.saved().get("x"), Some(&NbtTag::Int(7)), "{id} {x:?}");
        }
    }
}

#[test]
fn a_loot_table_goes_only_to_a_modelled_block_that_can_hold_one() {
    let cases = [
        ("minecraft:chest", Some("Items"), Ok(())),
        ("minecraft:hopper", Some("Items"), Ok(())),
        ("minecraft:decorated_pot", Some("item"), Ok(())),
        ("minecraft:brushable_block", None, Ok(())),
        ("minecraft:furnace", None, Err(NoLootTable)),
        ("minecraft:shulker_box", None, Err(NoLootTable)),
        ("example:unknown", None, Err(NoLootTable)),
    ];
    for (id, stacks, want) in cases {
        let mut input = NbtCompound::new();
        input.put_string("id", id.to_owned());
        input.put_int("unmodelled", 7);
        if stacks != Some("item") {
            input.put_string("LootTable", "example:old".to_owned());
            input.put_long("LootTableSeed", 5);
        }
        if let Some(stacks @ "Items") = stacks {
            input.put_list(stacks, Vec::new());
        }
        if let Some(stacks @ "item") = stacks {
            let mut item = NbtCompound::new();
            item.put_string("id", "minecraft:bread".to_owned());
            item.put_int("count", 1);
            input.put_component(stacks, item);
        }
        let mut saved = SavedBlockEntity::read(at_pos(&input), |_| JigsawFront::default()).unwrap();
        let before = saved.clone();
        assert_eq!(saved.set_loot("example:table".to_owned(), 0), want, "{id}");
        if want.is_err() {
            assert_eq!(saved, before, "{id}");
            continue;
        }
        assert_eq!(saved.saved().get_string("LootTable"), Some("example:table"));
        assert_eq!(saved.saved().get("LootTableSeed"), None, "{id}");
        assert_eq!(saved.saved().get_int("unmodelled"), Some(7), "{id}");
        if let Some(stacks) = stacks {
            assert_eq!(saved.saved().get(stacks), None, "{id}");
        }
        assert_eq!(saved.set_loot("example:table".to_owned(), 9), Ok(()));
        assert_eq!(saved.saved().get_long("LootTableSeed"), Some(9), "{id}");
    }
}

#[test]
fn a_container_holds_a_loot_table_or_stacks_and_never_both() {
    let cases = [
        ("minecraft:chest", r#"{LootTable:"a:b",Items:[]}"#, true),
        (
            "minecraft:chest",
            r#"{LootTable:"a:b",Items:[{Slot:0b,id:"minecraft:bread"}]}"#,
            false,
        ),
        (
            "minecraft:hopper",
            r#"{LootTable:"a:b",Items:[{Slot:0b,id:"minecraft:bread"}]}"#,
            false,
        ),
        ("minecraft:barrel", "{LootTableSeed:0L}", false),
        (
            "minecraft:dispenser",
            r#"{LootTable:"a:b",LootTableSeed:5L}"#,
            true,
        ),
        (
            "minecraft:decorated_pot",
            r#"{LootTable:"a:b",item:{id:"minecraft:bread"}}"#,
            false,
        ),
        ("minecraft:decorated_pot", "{LootTableSeed:5L}", false),
        (
            "minecraft:brushable_block",
            r#"{LootTable:"a:b",item:{id:"minecraft:bread"}}"#,
            true,
        ),
    ];
    for (id, keys, decodes) in cases {
        let mut input = match mcrs_minecraft_snbt::parse_tag(keys) {
            Ok(NbtTag::Compound(input)) => input,
            other => panic!("{keys}: {other:?}"),
        };
        input.put_string("id", id.to_owned());
        let read = SavedBlockEntity::read(at_pos(&input), |_| JigsawFront::default());
        assert_eq!(read.is_ok(), decodes, "{id} {keys}");
    }
}
