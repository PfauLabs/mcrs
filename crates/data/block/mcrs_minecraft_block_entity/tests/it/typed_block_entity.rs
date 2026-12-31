use mcrs_minecraft_nbt::TagRef;
use std::collections::BTreeMap;

use mcrs_minecraft_codec::Holder;
use mcrs_minecraft_game_registries::banner_pattern::BannerPattern;
use mcrs_minecraft_item::DyeColor;
use mcrs_minecraft_nbt::NbtCompound;
use mcrs_minecraft_nbt::NbtTag;
use mcrs_minecraft_nbt_serde::{from_tag, to_nbt_compound};
use mcrs_minecraft_resource::rl;
use mcrs_voxel::BlockPos;

use mcrs_minecraft_block_entity::{
    BannerLayer, BeeOccupant, ContainerData, EndGatewayData, FurnaceData, HopperData, JigsawFront,
    Joint, SavedBlockEntity, SavedItem, SignText, Text, TypedBlockEntity, Uuid, VaultConfig,
    is_loot_container,
};
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;

use crate::read_in_own_block;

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
    lock.insert("items", "minecraft:tripwire_hook".to_owned());
    NbtTag::Compound(lock)
}

fn bread() -> NbtCompound {
    let mut item = NbtCompound::new();
    item.insert("Slot", 4_i8);
    item.insert("id", "minecraft:bread".to_owned());
    item.insert("count", 2);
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
    sherds.insert("back", "minecraft:brick".to_owned());
    let mut profile = NbtCompound::new();
    profile.insert("name", "Steve".to_owned());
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
            normal_config: Some(NbtTag::from("minecraft:trial_chamber/breeze".to_owned())),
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
        placed.insert(axis, value);
    }
    placed
}

fn decoded(compound: NbtCompound) -> Option<TypedBlockEntity> {
    let read = read_in_own_block(compound);
    if read.fault.is_some() {
        return None;
    }
    TypedBlockEntity::from_compound(read.entity.saved()).ok()
}

#[test]
fn every_kind_round_trips_and_is_named_by_its_id() {
    let all = one_of_each();
    assert_eq!(all.len(), TypedBlockEntity::KINDS.len());
    for entity in all {
        let compound = to_nbt_compound(&entity).unwrap();
        let id = compound.get_str("id").unwrap();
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
        Some(NbtTag::from(vec![5, 6, 7]).view())
    );
    let mut compound = NbtCompound::new();
    compound.insert("id", "minecraft:end_gateway".to_owned());
    for (axis, value) in [("x", 1), ("y", -2), ("z", 3)] {
        compound.insert(axis, value);
    }
    let Ok(TypedBlockEntity::EndGateway(read)) = TypedBlockEntity::from_compound(&compound) else {
        panic!("an end gateway");
    };
    assert_eq!((read.age, read.exit_portal), (0, None));
}

#[test]
fn a_sign_without_texts_reads_them_as_blank() {
    let mut compound = NbtCompound::new();
    compound.insert("id", "minecraft:sign".to_owned());
    for (axis, value) in [("x", 1), ("y", -2), ("z", 3)] {
        compound.insert(axis, value);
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
    components.insert("ints", NbtTag::from(vec![1, 2]));
    components.insert("longs", NbtTag::from(vec![3_i64]));
    components.insert("bytes", NbtTag::ByteArray(vec![4u8].into()));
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
        matches!(loaded_components.get("ints"), Some(TagRef::IntArray(_))),
        "{:?}",
        loaded_components.get("ints")
    );
    assert!(matches!(
        loaded_components.get("longs"),
        Some(TagRef::LongArray(_))
    ));
    assert!(matches!(
        loaded_components.get("bytes"),
        Some(TagRef::ByteArray(_))
    ));
    assert_eq!(loaded, hopper);
}

#[test]
fn foreign_ids_are_not_entities_and_only_containers_want_a_seed() {
    let mut nbt = NbtCompound::new();
    nbt.insert("id", "example:unknown".to_owned());
    assert!(read_in_own_block(nbt).entity.is_opaque());
    assert!(is_loot_container(BlockEntityType::Chest));
    assert!(!is_loot_container(BlockEntityType::BrushableBlock));
    assert!(!is_loot_container(BlockEntityType::StructureBlock));
}

#[test]
fn short_timers_load_as_ints_and_save_as_ints() {
    let mut nbt = NbtCompound::new();
    nbt.insert("id", "minecraft:furnace".to_owned());
    nbt.insert("cooking_time_spent", 12_i16);
    nbt.insert("lit_total_time", 3_i8);
    let entity = decoded(at_pos(&nbt)).unwrap();
    let TypedBlockEntity::Furnace(data) = &entity else {
        panic!("a furnace");
    };
    assert_eq!(data.cooking_time_spent, 12);
    assert_eq!(data.lit_total_time, 3);
    assert_eq!(data.speed_multiplier, 1.0);
    let compound = to_nbt_compound(&entity).unwrap();
    assert_eq!(compound.get("cooking_time_spent"), Some(TagRef::Int(12)));
    assert_eq!(compound.get("lit_total_time"), Some(TagRef::Int(3)));
    assert_eq!(compound.get("speed_multiplier"), Some(TagRef::Float(1.0)));
    assert!(compound.get("RecipesUsed").is_none());
}

#[test]
fn text_collapses_a_bare_literal_and_keeps_a_styled_one() {
    let mut literal = NbtCompound::new();
    literal.insert("text", "a".to_owned());
    let mut styled = literal.clone();
    styled.insert("color", "red".to_owned());
    let mut nbt = NbtCompound::new();
    nbt.insert("id", "minecraft:banner".to_owned());
    nbt.insert("CustomName", literal);
    let banner = decoded(at_pos(&nbt)).unwrap();
    let TypedBlockEntity::Banner { custom_name, .. } = &banner else {
        panic!("a banner");
    };
    assert_eq!(custom_name, &Some(Text::Plain("a".to_owned())));
    let mut nbt = NbtCompound::new();
    nbt.insert("id", "minecraft:banner".to_owned());
    nbt.insert("CustomName", styled.clone());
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
        Some(NbtTag::Compound(styled).view())
    );
}

#[test]
fn defaults_fill_what_a_template_omits() {
    let load = |id: &str| {
        let mut nbt = NbtCompound::new();
        nbt.insert("id", id.to_owned());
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
        Some(TagRef::Long(-1))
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
        config
            .get_compound("key_item")
            .unwrap()
            .get_str("id")
            .as_deref(),
        Some("minecraft:trial_key")
    );
    assert_eq!(
        saved.get("shared_data"),
        Some(NbtTag::Compound(NbtCompound::new()).view())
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
    assert_eq!(compound.get("is_waxed"), Some(TagRef::Byte(0)));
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
    selector.insert("tick", -1_i64);
    let mut listener = NbtCompound::new();
    listener.insert("selector", selector);
    listener.insert("event_delay", 0);
    listener
}

#[test]
fn a_saved_item_list_is_kept_as_written() {
    let mut item = NbtCompound::new();
    item.insert("Slot", 7_i8);
    item.insert("id", "minecraft:bread".to_owned());
    item.insert("count", 100);
    item.insert("unknown", "kept".to_owned());
    let items = NbtTag::from(vec![NbtTag::Compound(item)]);
    let mut chest = NbtCompound::new();
    chest.insert("id", "minecraft:chest".to_owned());
    for (axis, value) in [("x", 1), ("y", -2), ("z", 3)] {
        chest.insert(axis, value);
    }
    chest.insert("Items", items.clone());
    let read = TypedBlockEntity::from_compound(&chest).unwrap();
    let written = to_nbt_compound(&read).unwrap();
    let only_items = |tag: Option<TagRef<'_>>| {
        let mut compound = NbtCompound::new();
        compound.insert("Items", tag.unwrap().to_tag());
        let mut network = Vec::new();
        compound.write_network(&mut network).unwrap();
        network
    };
    assert_eq!(
        only_items(written.get("Items")),
        only_items(Some(items.view())),
        "the reader keeps the slot first, the unknown key and the count 100"
    );
}

fn with_unknown_keys(tag: &mut NbtTag) {
    match tag {
        NbtTag::Compound(compound) => with_unknown_keys_in(compound),
        NbtTag::List(entries) => entries.items_mut().iter_mut().for_each(with_unknown_keys),
        _ => {}
    }
}

fn with_unknown_keys_in(compound: &mut NbtCompound) {
    for (_, child) in compound.iter_mut() {
        with_unknown_keys(child);
    }
    compound.insert("unmodelled", 7);
}

fn assert_same(actual: &NbtCompound, expected: &NbtCompound, id: &str) {
    assert!(
        actual.eq_unordered(expected),
        "{id}: {actual:?} != {expected:?}"
    );
}

#[test]
fn unknown_keys_of_every_typed_kind_survive_load_save_and_a_move() {
    for entity in one_of_each() {
        let stored = to_nbt_compound(&entity).unwrap();
        let mut input = read_in_own_block(stored).entity.saved().clone();
        with_unknown_keys_in(&mut input);
        let id = input.get_str("id").unwrap().into_owned();
        let saved = read_in_own_block(input.clone()).entity;
        assert!(!saved.is_opaque(), "{id}");
        assert_same(saved.saved(), &input, &id);

        let to = BlockPos::new(POS.x + 1, POS.y, POS.z);
        let front = JigsawFront::default();
        let moved = SavedBlockEntity::read_placed(input.clone(), entity.kind(), to, front).entity;
        input.insert("x", to.x);
        assert_same(moved.saved(), &input, &id);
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
            input.insert("id", id.to_owned());
            input.insert("x", x.clone());
            input.insert("y", -2_i16);
            input.insert("z", 3_i64);
            let saved = read_in_own_block(input).entity;
            assert_eq!(
                saved.position(),
                Some(BlockPos::new(7, -2, 3)),
                "{id} {x:?}"
            );
            assert_eq!(saved.saved().get("x"), Some(TagRef::Int(7)), "{id} {x:?}");
        }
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
        input.insert("id", id.to_owned());
        let read = read_in_own_block(at_pos(&input));
        assert_eq!(read.fault.is_none(), decodes, "{id} {keys}");
    }
}

#[test]
fn a_stack_that_does_not_decode_leaves_its_block_entity_in_the_world() {
    let stack = |slot: i8, count: i32| {
        let mut item = NbtCompound::new();
        item.insert("Slot", slot);
        item.insert("id", "minecraft:bread".to_owned());
        item.insert("count", count);
        NbtTag::Compound(item)
    };
    for kind in [
        BlockEntityType::Chest,
        BlockEntityType::Campfire,
        BlockEntityType::Shelf,
        BlockEntityType::Lectern,
        BlockEntityType::DecoratedPot,
        BlockEntityType::BrushableBlock,
    ] {
        for count in [0, 100, -1] {
            let mut compound = NbtCompound::new();
            compound.insert("id", kind.as_static_str().to_owned());
            for (axis, value) in [("x", 1), ("y", -2), ("z", 3)] {
                compound.insert(axis, value);
            }
            match kind {
                BlockEntityType::Lectern => {
                    compound.insert("Book", stack(0, count));
                }
                BlockEntityType::DecoratedPot | BlockEntityType::BrushableBlock => {
                    compound.insert("item", stack(0, count));
                }
                _ => {
                    compound.insert("Items", vec![stack(0, 2), stack(1, count), stack(2, 3)]);
                }
            }
            let loaded = read_in_own_block(compound.clone());
            assert!(loaded.fault.is_some(), "{kind:?} {count}");
            assert!(!loaded.entity.is_opaque(), "{kind:?} {count}");
            let mut saved = loaded.entity.saved().clone();
            saved.retain(|key, _| compound.contains_key(key));
            assert!(
                NbtTag::Compound(saved).eq_unordered(&NbtTag::Compound(compound)),
                "{kind:?} {count}"
            );
        }
    }
}
