use mcrs_minecraft_nbt::TagRef;
use std::borrow::Cow;
use std::collections::BTreeMap;

use bevy_ecs::hierarchy::Children;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_item::ItemCommandsExt;
use mcrs_minecraft_engine_item::StackCommandsExt;
use mcrs_minecraft_engine_player_flow::UnreadablePlayerDat;
use mcrs_minecraft_engine_player_flow::apply_join_snapshot;
use mcrs_minecraft_engine_shared::{CaptureCause, PersistedSnapshot};
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_nbt::NbtCompound;
use mcrs_minecraft_nbt::NbtTag;
use mcrs_minecraft_snbt::parse_compound;

use crate::fixture::DIRT;
use crate::fixture::STONE;
use crate::fixture::app;
use crate::fixture::by_key;
use crate::fixture::capture_file;
use crate::fixture::holders;
use crate::fixture::patched_stone;
use crate::fixture::restore;
use crate::fixture::saved;
use crate::fixture::slot_stack;
use crate::fixture::slotted;
use crate::fixture::stacks;

#[test]
fn inv_sav_001_002_a_file_loads_into_its_slots_and_an_autosave_writes_it_back() {
    let inventory = vec![slotted(0, "stone", 5), slotted(35, "dirt", 99)];
    let equipment = BTreeMap::from([
        ("feet".to_owned(), saved("stone", 3)),
        ("offhand".to_owned(), saved("dirt", 1)),
        ("body".to_owned(), saved("stone", 2)),
    ]);
    let cases = [(4, 4), (8, 8), (9, 0), (-1, 0)];
    for (file_selected, selected) in cases {
        let mut app = app();
        let world = app.world_mut();
        let mut file = PersistedSnapshot::new();
        file.put(&["Inventory"], &inventory).expect("the inventory");
        file.put(&["SelectedItemSlot"], &file_selected)
            .expect("the selected slot");
        file.put(&["equipment"], &equipment).expect("the equipment");
        let player = restore(world, &file);

        assert_eq!(
            stacks(world, player),
            [(0, STONE, 5), (35, DIRT, 99), (36, STONE, 3), (40, DIRT, 1)],
            "the stacks of the file, past the maximum stack size and the armour filter"
        );
        assert_eq!(
            world.get::<Selected>(player),
            Some(&Selected(selected)),
            "the file gives the selected slot {file_selected}"
        );
        assert_eq!(
            world.get::<Children>(player).map(|children| children.len()),
            Some(3),
            "the spawn and the file give the player one set of holders"
        );
        let holders = holders(world, player);
        for holder in [holders.cursor, holders.craft_grid, holders.craft_result] {
            assert!(
                stacks(world, holder).is_empty(),
                "a load fills no other holder"
            );
        }

        let written = capture_file(world, player, CaptureCause::Autosave);
        let main = written
            .get_as::<Vec<NbtCompound>>(&["Inventory"])
            .expect("the inventory decodes")
            .expect("the inventory");
        let main: Vec<_> = main.iter().map(by_key).collect();
        let expected: Vec<_> = inventory.iter().map(by_key).collect();
        assert_eq!(
            main, expected,
            "the main slots: Slot, id and count, and no components"
        );
        let worn = written
            .get_as::<BTreeMap<String, NbtCompound>>(&["equipment"])
            .expect("the equipment decodes")
            .expect("the equipment");
        let worn: BTreeMap<_, _> = worn
            .iter()
            .map(|(key, saved)| (key.as_str(), by_key(saved)))
            .collect();
        let expected: BTreeMap<_, _> = equipment
            .iter()
            .map(|(key, saved)| (key.as_str(), by_key(saved)))
            .collect();
        assert_eq!(
            worn, expected,
            "the armour, the off hand, the other keys: id and count, and no components"
        );
        assert_eq!(
            written.get_as::<i32>(&["SelectedItemSlot"]).ok().flatten(),
            Some(i32::from(selected)),
            "the selected slot"
        );
    }
}

fn components(saved: &NbtCompound) -> Option<BTreeMap<Cow<'_, str>, TagRef<'_>>> {
    match saved.get("components") {
        Some(TagRef::Compound(components)) => Some(by_key(components)),
        _ => None,
    }
}

#[test]
fn inv_sav_001_002_a_stack_keeps_its_patch_through_the_file() {
    let mut saving = app();
    let saving = saving.world_mut();
    let player = restore(saving, &PersistedSnapshot::new());
    saving
        .commands()
        .spawn_stack(patched_stone())
        .put_at(player, 9);
    saving.flush();

    let file = capture_file(saving, player, CaptureCause::Autosave);
    let main = file
        .get_as::<Vec<NbtCompound>>(&["Inventory"])
        .expect("the inventory decodes")
        .expect("the inventory");
    let [written] = main.as_slice() else {
        panic!("one main slot, not {main:?}");
    };
    let expected = parse_compound(
        r#"{Slot:9b,id:"minecraft:stone",count:3,components:{"minecraft:custom_name":"Rock","minecraft:enchantments":{"minecraft:aqua_affinity":2}}}"#,
    )
    .expect("the test input is valid SNBT");
    assert_eq!(
        components(written),
        components(&expected),
        "each component of the patch"
    );
    let mut written = by_key(written);
    let mut expected = by_key(&expected);
    written.remove("components");
    expected.remove("components");
    assert_eq!(written, expected, "the slot, the item and the count");

    let mut loading = app();
    let loading = loading.world_mut();
    let player = restore(loading, &file);
    assert_eq!(
        slot_stack(loading, player, 9),
        Some(patched_stone()),
        "the loaded stack holds the patch"
    );
}

#[test]
fn inv_slt_002_a_player_without_a_file_gets_four_empty_holders() {
    let mut app = app();
    let world = app.world_mut();
    let player = restore(world, &PersistedSnapshot::new());

    let holders = holders(world, player);
    let sizes = [
        player,
        holders.cursor,
        holders.craft_grid,
        holders.craft_result,
    ]
    .map(|holder| {
        let slots = world.get::<Slots>(holder);
        slots.map(|slots| (slots.len(), slots.occupied().count()))
    });
    assert_eq!(
        sizes,
        [Some((41, 0)), Some((1, 0)), Some((4, 0)), Some((1, 0))],
        "41 slots, the cursor, the craft grid and the craft result, all empty"
    );
    assert_eq!(world.get::<Selected>(player), Some(&Selected(0)));
}

#[test]
fn a_selected_slot_saved_as_a_byte_loads() {
    let mut app = app();
    let world = app.world_mut();
    let mut file = PersistedSnapshot::new();
    file.put(&["SelectedItemSlot"], &4_i8)
        .expect("the selected slot");
    let player = restore(world, &file);

    assert_eq!(world.get::<Selected>(player), Some(&Selected(4)));
}

#[test]
fn a_file_with_a_stack_that_does_not_load_is_unreadable() {
    let hovering = |id: &str| {
        let components = format!(
            r#"{{"minecraft:custom_name": {{text: "x", hover_event: {{action: "show_item", id: "{id}"}}}}}}"#
        );
        let mut stack = slotted(1, "stone", 1);
        stack.insert(
            "components",
            NbtTag::Compound(parse_compound(&components).expect("the components")),
        );
        stack
    };
    let cases = [
        (slotted(1, "no_such_item", 1), true),
        (hovering("minecraft:no_such_item"), true),
        (hovering("minecraft:dirt"), false),
    ];
    for (stack, unreadable) in cases {
        let inventory = vec![slotted(0, "stone", 5), stack.clone()];
        let mut app = app();
        let world = app.world_mut();
        let mut file = PersistedSnapshot::new();
        file.put(&["Inventory"], &inventory).expect("the inventory");
        let player = world.spawn(Player).id();

        apply_join_snapshot(world, player, &file);

        assert_eq!(
            world.get::<UnreadablePlayerDat>(player).is_some(),
            unreadable,
            "{stack:?}"
        );
    }
}
