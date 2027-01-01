use crate::common::encoded;
use mcrs_minecraft_item_stack_fixtures::raw_text;
use std::collections::HashMap;
use std::sync::LazyLock;

use mcrs_minecraft_container_click::{Click, ClickKind, Clicked};
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::UndecodedWireValue;
use mcrs_minecraft_item_stack_hash::HashScratch;
use mcrs_minecraft_item_stack_hash::hash_stack;
use mcrs_minecraft_item_stack_hash::matches_hashed;
use mcrs_minecraft_item_stack_saved::read_saved_bytes;
use mcrs_minecraft_item_stack_wire::HashedStack;
use mcrs_minecraft_item_stack_wire::WireError;
use mcrs_minecraft_item_stack_wire::WireItemCost;
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_item_stack_wire::WireStackWithLength;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_menu_key::menu_keys::MenuType;
use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol::{Bounded, Decode, Encode, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::*;
use mcrs_minecraft_protocol_clientbound::trade::MerchantOffer;
use mcrs_minecraft_protocol_serverbound::serverbound::*;
use mcrs_minecraft_registry_fixtures::{test_item_table, test_registries};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_text::Text as ItemText;
use mcrs_voxel::BlockPos;

static ITEMS: LazyLock<ItemTable> = LazyLock::new(test_item_table);

static GOLDEN: LazyLock<String> =
    LazyLock::new(|| mcrs_minecraft_fixtures::fixture("inventory_packets").text());

struct Fixture {
    ids: HashMap<(String, String), u16>,
    packets: HashMap<String, Vec<u8>>,
}

fn fixture() -> Fixture {
    let mut fixture = Fixture {
        ids: HashMap::new(),
        packets: HashMap::new(),
    };
    for line in GOLDEN.lines() {
        if let Some(rest) = line.strip_prefix("id ") {
            let [registry, name, id] = rest.split(' ').collect::<Vec<_>>()[..] else {
                panic!("malformed id line: {line}");
            };
            let id: u16 = id.parse().unwrap();
            fixture.ids.insert((registry.into(), name.into()), id);
        } else if let Some((name, hex)) = line.split_once(' ') {
            fixture.packets.insert(name.into(), crate::common::hex(hex));
        }
    }
    fixture
}

fn item(fixture: &Fixture, path: &str) -> Id<Item> {
    let id = Item::read(&format!("minecraft:{path}")).unwrap().id();
    assert_eq!(
        fixture
            .ids
            .get(&("item".into(), format!("minecraft:{path}"))),
        Some(&id.number())
    );
    id
}

fn decode<'a, P: Decode<'a>>(fixture: &'a Fixture, name: &str) -> (P, &'a [u8]) {
    let bytes = &fixture.packets[name][..];
    let mut r = bytes;
    let packet = P::decode(&mut r).unwrap_or_else(|e| panic!("{name}: {e:#}"));
    assert!(r.is_empty(), "{name}: {} trailing bytes", r.len());
    (packet, bytes)
}

fn check<'a, P: Encode + Decode<'a> + PartialEq + std::fmt::Debug>(
    fixture: &'a Fixture,
    name: &str,
    expected: P,
) {
    let (packet, bytes) = decode::<P>(fixture, name);
    assert_eq!(packet, expected, "{name}");
    assert_eq!(encoded(&expected), bytes, "{name}");
}

fn names() -> RegistryNames<'static> {
    RegistryNames::new(test_registries(), &ITEMS)
}

fn one(fixture: &Fixture, path: &str) -> ItemTemplate {
    let count = Count::new(1).expect("1 is a count");
    ItemTemplate::new(Kind(item(fixture, path).number()), count)
}

fn sword_stack(fixture: &Fixture, names: &RegistryNames<'_>) -> ItemTemplate {
    let mut template = one(fixture, "diamond_sword");
    let mut name = Vec::new();
    read_saved_bytes(
        ComponentType(DataComponentType::CustomName.id().number()),
        &Tag::String("named".into()),
        names,
        &mut name,
    )
    .expect("a string is a saved text")
    .expect("the custom name has a saved seed");
    for (component, bytes) in [
        (DataComponentType::CustomName, name),
        (DataComponentType::Damage, vec![7]),
        (DataComponentType::Unbreakable, Vec::new()),
    ] {
        template.put_entry(PatchEntry::Value(UndecodedWireValue::new(
            ComponentType(component.id().number()),
            bytes,
        )));
    }
    template
}

fn stack(f: &Fixture, path: &str, n: u8) -> ItemTemplate {
    ItemTemplate::new(
        Kind(item(f, path).number()),
        Count::new(n).expect("a count"),
    )
}

fn plain(f: &Fixture, path: &str, n: u8) -> WireStack {
    WireStack::write(Some(&stack(f, path, n)), &names()).expect("a plain stack has a wire form")
}

fn sword(f: &Fixture) -> WireStack {
    let names = names();
    let template = sword_stack(f, &names);
    let bare = ItemTemplate::new(template.kind, template.count);
    let written = |stack: &ItemTemplate| {
        WireStack::write(Some(stack), &names)
            .expect("the sword has a wire form")
            .bytes()
            .to_vec()
    };
    let bare = written(&bare);
    let head = &bare[..bare.len() - 2];
    let mut frame = head.to_vec();
    frame.extend_from_slice(&[3, 0]);
    for component in [
        DataComponentType::Damage,
        DataComponentType::CustomName,
        DataComponentType::Unbreakable,
    ] {
        let component = ComponentType(component.id().number());
        let mut single = template.clone();
        single.retain(
            |entry| matches!(entry, PatchEntry::Value(value) if value.component() == component),
        );
        frame.extend_from_slice(&written(&single)[head.len() + 2..]);
    }
    WireStack::decode(&mut frame.as_slice()).expect("the sword frame decodes")
}

fn clientbound_container_packets_are_the_games_bytes() {
    let f = &fixture();
    check(
        f,
        "container_set_slot",
        ClientboundContainerSetSlot {
            container_id: VarInt(3),
            state_seqno: VarInt(7),
            slot: 5,
            item: sword(f),
        },
    );
    check(
        f,
        "container_set_slot_empty",
        ClientboundContainerSetSlot {
            container_id: VarInt(0),
            state_seqno: VarInt(1),
            slot: -1,
            item: WireStack::EMPTY,
        },
    );
    let mut player = vec![WireStack::EMPTY; 46];
    player[9] = plain(f, "apple", 3);
    player[36] = sword(f);
    player[45] = plain(f, "stone", 16);
    check(
        f,
        "container_set_content",
        ClientboundContainerSetContent {
            container_id: VarInt(0),
            state_seqno: VarInt(5),
            slot_data: player,
            carried_item: plain(f, "stone", 64),
        },
    );
    let mut chest = vec![WireStack::EMPTY; 63];
    chest[0] = plain(f, "diamond", 5);
    chest[26] = plain(f, "emerald", 1);
    chest[27] = plain(f, "apple", 2);
    chest[62] = plain(f, "stone", 1);
    check(
        f,
        "container_set_content_chest",
        ClientboundContainerSetContent {
            container_id: VarInt(1),
            state_seqno: VarInt(2),
            slot_data: chest,
            carried_item: WireStack::EMPTY,
        },
    );
    check(
        f,
        "open_screen",
        ClientboundOpenScreen {
            container_id: VarInt(1),
            menu_type: MenuType::Generic9x3,
            title: raw_text(&<ItemText>::text("Chest")).expect("the text encodes"),
        },
    );
    check(
        f,
        "container_close",
        ClientboundContainerClose {
            container_id: VarInt(2),
        },
    );
    check(
        f,
        "container_set_data",
        ClientboundContainerSetData {
            container_id: VarInt(1),
            id: 2,
            value: 300,
        },
    );
}

fn clientbound_player_inventory_packets_are_the_games_bytes() {
    let f = &fixture();
    check(
        f,
        "set_cursor_item",
        ClientboundSetCursorItem {
            contents: plain(f, "stone", 64),
        },
    );
    check(
        f,
        "set_player_inventory",
        ClientboundSetPlayerInventory {
            slot: VarInt(36),
            contents: plain(f, "apple", 3),
        },
    );
    check(
        f,
        "set_held_slot",
        ClientboundSetHeldSlot { slot: VarInt(4) },
    );
    check(
        f,
        "take_item_entity",
        ClientboundTakeItemEntity {
            item_id: VarInt(10),
            player_id: VarInt(20),
            amount: VarInt(3),
        },
    );
}

fn serverbound_container_packets_are_the_games_bytes() {
    let f = &fixture();
    let items = test_item_table();
    let names = RegistryNames::new(test_registries(), &items);
    let (packet, bytes) = decode::<ServerboundSetCreativeModeSlot>(f, "set_creative_mode_slot");
    assert_eq!(encoded(&packet), bytes);
    assert_eq!(packet.slot, 36);
    assert_eq!(
        packet.item.read(&names, &mut Budget::default()),
        Ok(Some(sword_stack(f, &names)))
    );
    check(
        f,
        "set_creative_mode_slot_empty",
        ServerboundSetCreativeModeSlot {
            slot: -1,
            item: WireStackWithLength::EMPTY,
        },
    );
    check(
        f,
        "sb_container_close",
        ServerboundContainerClose {
            container_id: VarInt(3),
        },
    );
    check(
        f,
        "container_button_click",
        ServerboundContainerButtonClick {
            container_id: VarInt(1),
            button_id: VarInt(2),
        },
    );
    check(
        f,
        "container_slot_state_changed",
        ServerboundContainerSlotStateChanged {
            slot_id: VarInt(5),
            container_id: VarInt(1),
            new_state: true,
        },
    );
    check(
        f,
        "rename_item",
        ServerboundRenameItem { name: "Excalibur" },
    );
    check(
        f,
        "select_trade",
        ServerboundSelectTrade { item: VarInt(1) },
    );
    check(
        f,
        "edit_book",
        ServerboundEditBook {
            slot: VarInt(0),
            pages: Bounded(vec![Bounded("page one"), Bounded("page two")]),
            title: Some(Bounded("Title")),
        },
    );
    check(
        f,
        "edit_book_untitled",
        ServerboundEditBook {
            slot: VarInt(1),
            pages: Bounded(vec![]),
            title: None,
        },
    );
    check(
        f,
        "pick_item_from_block",
        ServerboundPickItemFromBlock {
            pos: BlockPos::new(1, -2, 3),
            include_data: true,
        },
    );
    check(
        f,
        "pick_item_from_entity",
        ServerboundPickItemFromEntity {
            id: VarInt(42),
            include_data: false,
        },
    );
}

fn with_value(
    mut template: ItemTemplate,
    component: DataComponentType,
    bytes: Vec<u8>,
) -> ItemTemplate {
    template.put_entry(PatchEntry::Value(UndecodedWireValue::new(
        ComponentType(component.id().number()),
        bytes,
    )));
    template
}

fn cost(template: &ItemTemplate) -> WireItemCost {
    WireItemCost::write(template, &names()).expect("an item cost has a wire form")
}

fn offers(f: &Fixture) -> Vec<MerchantOffer> {
    let names = names();
    let mut x = Vec::new();
    read_saved_bytes(
        ComponentType(DataComponentType::CustomName.id().number()),
        &Tag::String("x".into()),
        &names,
        &mut x,
    )
    .expect("a string is a saved text")
    .expect("the custom name has a saved seed");
    let diamond = with_value(
        with_value(
            stack(f, "diamond", 1),
            DataComponentType::MaxStackSize,
            vec![16],
        ),
        DataComponentType::CustomName,
        x,
    );
    let sword = with_value(
        stack(f, "diamond_sword", 1),
        DataComponentType::Damage,
        vec![3],
    );
    vec![
        MerchantOffer {
            cost_a: cost(&stack(f, "emerald", 3)),
            result: plain(f, "apple", 2),
            cost_b: None,
            uses: 1,
            max_uses: 12,
            xp: 5,
            special_price_diff: -1,
            price_multiplier: 0.05,
            demand: 2,
        },
        MerchantOffer {
            cost_a: cost(&diamond),
            result: WireStack::write(Some(&sword), &names).expect("the sword has a wire form"),
            cost_b: Some(cost(&stack(f, "stone", 4))),
            uses: 4,
            max_uses: 4,
            xp: 0,
            special_price_diff: 0,
            price_multiplier: 0.2,
            demand: 0,
        },
    ]
}

fn merchant_offers() {
    let f = &fixture();
    let offers = offers(f);
    check(
        f,
        "merchant_offers",
        ClientboundMerchantOffers {
            container_id: VarInt(5),
            offers: offers.clone(),
            villager_level: VarInt(2),
            villager_xp: VarInt(15),
            show_progress: true,
            can_restock: false,
        },
    );
    let (packet, _) = decode::<ClientboundMerchantOffers>(f, "merchant_offers");
    let resolved = packet.offers;
    assert_eq!(resolved, offers);
    assert!(!resolved[0].is_out_of_stock());
    assert!(resolved[1].is_out_of_stock());
    check(
        f,
        "merchant_offers_empty",
        ClientboundMerchantOffers {
            container_id: VarInt(1),
            offers: vec![],
            villager_level: VarInt(1),
            villager_xp: VarInt(0),
            show_progress: false,
            can_restock: true,
        },
    );
}

fn an_offer_never_sells_an_empty_stack() {
    let f = &fixture();
    let mut offer = offers(f).remove(0);
    offer.result = WireStack::EMPTY;
    let error = offer.encode(&mut Vec::new()).unwrap_err();
    assert!(error.to_string().contains("Empty ItemStack not allowed"));
    let mut bytes = f.packets["merchant_offers"].clone();
    let result_count = 6;
    assert_eq!(bytes[result_count], 2);
    bytes[result_count] = 0;
    let mut r = &bytes[..];
    let error = ClientboundMerchantOffers::decode(&mut r).unwrap_err();
    assert!(format!("{error:#}").contains("Empty ItemStack not allowed"));
}

fn an_item_cost_refuses_air_a_count_out_of_range_and_a_repeated_type() {
    let names = names();
    for (case, hex) in [
        ("count 0", "8C080000"),
        ("count 100", "8C086400"),
        ("max_stack_size two times", "8B08010201100110"),
    ] {
        let bytes = crate::common::hex(hex);
        let refused = WireItemCost::decode(&mut bytes.as_slice())
            .map_err(drop)
            .and_then(|cost| {
                cost.read(&names, &mut Budget::default())
                    .map(drop)
                    .map_err(drop)
            });
        assert!(refused.is_err(), "{case}");
    }

    let f = &fixture();
    let mut offer = offers(f).remove(0);
    offer.cost_b = None;
    let air = crate::common::hex("000100");
    let whole = encoded(&offer);
    let cost_a = encoded(&offer.cost_a).len();
    let result = encoded(&offer.result).len();
    let (head, after_result) = whole.split_at(cost_a + result);
    let [0, rest @ ..] = after_result else {
        panic!("the offer has no second cost");
    };
    for (case, wire) in [
        (
            "air as the first cost",
            [&air[..], &whole[cost_a..]].concat(),
        ),
        (
            "air as the second cost",
            [head, &[1], &air[..], rest].concat(),
        ),
    ] {
        let error = MerchantOffer::decode(&mut wire.as_slice()).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("An item cost of air is not allowed"),
            "{case}: {error}"
        );
    }
}

#[test]
fn merchant_offers_round_trip_and_refuse_empty_results_and_bad_costs() {
    merchant_offers();
    an_offer_never_sells_an_empty_stack();
    an_item_cost_refuses_air_a_count_out_of_range_and_a_repeated_type();
}

fn container_click_carries_hashed_slots() {
    let f = &fixture();
    let (packet, bytes) = decode::<ServerboundContainerClick>(f, "container_click");
    assert_eq!(encoded(&packet), bytes);
    assert_eq!(packet.container_id, VarInt(1));
    assert_eq!(packet.state_seqno, VarInt(2));
    assert_eq!(
        packet.click,
        Click {
            kind: ClickKind::PickUp,
            button: 0,
            clicked: Clicked::Entry(3),
        }
    );
    let [(4, None), (3, Some(changed))] = &packet.changed_slots.0[..] else {
        panic!("{:?}", packet.changed_slots);
    };
    let items = test_item_table();
    let names = RegistryNames::new(test_registries(), &items);
    let mut scratch = HashScratch::default();
    let sword = sword_stack(f, &names);
    assert_eq!(
        matches_hashed(Some(changed), Some(&sword), &names, &mut scratch),
        Ok(true)
    );
    assert_eq!(
        packet.carried_item,
        hash_stack(Some(&one(f, "apple")), &names, &mut scratch).unwrap()
    );
}

#[test]
fn the_container_and_player_inventory_packets_are_the_games_bytes() {
    clientbound_container_packets_are_the_games_bytes();
    clientbound_player_inventory_packets_are_the_games_bytes();
    serverbound_container_packets_are_the_games_bytes();
    container_click_carries_hashed_slots();
}

#[test]
fn container_click_bounds_the_changed_slots() {
    let f = &fixture();
    let (packet, _) = decode::<ServerboundContainerClick>(f, "container_click");
    let mut oversized = packet.clone();
    oversized.changed_slots = Bounded(vec![(0, None); MAX_CHANGED_SLOTS + 1]);
    assert!(oversized.encode(&mut Vec::new()).is_err());
    let mut bytes = Vec::new();
    packet.container_id.encode(&mut bytes).unwrap();
    packet.state_seqno.encode(&mut bytes).unwrap();
    packet.click.encode(&mut bytes).unwrap();
    VarInt(MAX_CHANGED_SLOTS as i32 + 1)
        .encode(&mut bytes)
        .unwrap();
    for _ in 0..=MAX_CHANGED_SLOTS {
        (0u16, None::<HashedStack>).encode(&mut bytes).unwrap();
    }
    packet.carried_item.encode(&mut bytes).unwrap();
    assert!(ServerboundContainerClick::decode(&mut &bytes[..]).is_err());
}

#[test]
fn click_reads_the_slot_the_button_and_the_kind_id() {
    let cases = [
        (3i16, 0, ClickKind::PickUp, Clicked::Entry(3)),
        (-999, 1, ClickKind::QuickMove, Clicked::Outside),
        (-1, 2, ClickKind::Swap, Clicked::Nowhere),
        (-5, 3, ClickKind::Clone, Clicked::Nowhere),
        (0, 4, ClickKind::Throw, Clicked::Entry(0)),
        (-999, 5, ClickKind::Drag, Clicked::Outside),
        (7, 6, ClickKind::PickUpAll, Clicked::Entry(7)),
    ];
    for (slot, id, kind, clicked) in cases {
        let mut bytes = Vec::new();
        slot.encode(&mut bytes).unwrap();
        1u8.encode(&mut bytes).unwrap();
        VarInt(id).encode(&mut bytes).unwrap();
        let click = Click::decode(&mut &bytes[..]).unwrap();
        let expected = Click {
            kind,
            button: 1,
            clicked,
        };
        assert_eq!(click, expected, "slot {slot}, kind id {id}");
    }
    let mut unknown = Vec::new();
    0i16.encode(&mut unknown).unwrap();
    0u8.encode(&mut unknown).unwrap();
    VarInt(7).encode(&mut unknown).unwrap();
    assert!(Click::decode(&mut &unknown[..]).is_err());
}

#[test]
fn edit_book_bounds_pages_and_title() {
    let mut out = Vec::new();
    let long = "x".repeat(MAX_BOOK_PAGE_CHARS + 1);
    let packet = ServerboundEditBook {
        slot: VarInt(0),
        pages: Bounded(vec![Bounded(long.as_str())]),
        title: None,
    };
    assert!(packet.encode(&mut out).is_err());
    let packet = ServerboundEditBook {
        slot: VarInt(0),
        pages: Bounded(vec![Bounded("ok"); MAX_BOOK_PAGES + 1]),
        title: None,
    };
    assert!(packet.encode(&mut out).is_err());
    let title = "t".repeat(MAX_BOOK_TITLE_CHARS + 1);
    let packet = ServerboundEditBook {
        slot: VarInt(0),
        pages: Bounded(vec![]),
        title: Some(Bounded(title.as_str())),
    };
    assert!(packet.encode(&mut out).is_err());
}

#[test]
fn edit_book_refuses_one_page_past_the_limit_on_decode() {
    let book = |pages: usize| {
        let mut bytes = vec![0, u8::try_from(pages).expect("below 128 pages")];
        for _ in 0..pages {
            bytes.extend_from_slice(&[1, b'x']);
        }
        bytes.push(0);
        bytes
    };
    assert!(
        ServerboundEditBook::decode(&mut book(MAX_BOOK_PAGES).as_slice()).is_ok(),
        "a book at the page limit decodes"
    );
    assert!(
        ServerboundEditBook::decode(&mut book(MAX_BOOK_PAGES + 1).as_slice()).is_err(),
        "a book past the page limit is refused"
    );
}

const CUSTOM_DATA: usize = 0;
const CUSTOM_NAME: usize = 6;
const WRITTEN_BOOK_CONTENT: usize = 58;
const CONTAINER: usize = 78;

fn var_int(value: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    VarInt(i32::try_from(value).expect("the test lengths fit in 32 bits"))
        .encode(&mut bytes)
        .expect("a Vec takes every byte");
    bytes
}

fn byte_array_under_a(length: usize) -> Vec<u8> {
    let declared = i32::try_from(length).expect("the test lengths fit in 32 bits");
    let mut nbt = vec![10, 7, 0, 1, b'a'];
    nbt.extend_from_slice(&declared.to_be_bytes());
    nbt.resize(nbt.len() + length, 0);
    nbt.push(0);
    nbt
}

fn byte_list_under_a(length: usize) -> Vec<u8> {
    let declared = i32::try_from(length).expect("the test lengths fit in 32 bits");
    let mut nbt = vec![10, 9, 0, 1, b'a', 1];
    nbt.extend_from_slice(&declared.to_be_bytes());
    nbt.resize(nbt.len() + length, 0);
    nbt.push(0);
    nbt
}

fn with_component(kind: usize, value: &[u8]) -> Vec<u8> {
    [var_int(1), var_int(0), var_int(kind), value.to_vec()].concat()
}

fn creative_slot(kind: usize, value: &[u8]) -> Vec<u8> {
    let component = [var_int(value.len()), value.to_vec()].concat();
    [
        36i16.to_be_bytes().to_vec(),
        var_int(1),
        var_int(1),
        with_component(kind, &component),
    ]
    .concat()
}

fn container_of_two(custom_data: &[u8]) -> Vec<u8> {
    let template = [
        vec![1],
        var_int(1),
        var_int(1),
        with_component(CUSTOM_DATA, custom_data),
    ]
    .concat();
    [var_int(2), template.clone(), template].concat()
}

fn text(content: &str) -> Vec<u8> {
    let length = u16::try_from(content.len()).expect("the text fits a String");
    [
        vec![8],
        length.to_be_bytes().to_vec(),
        content.as_bytes().to_vec(),
    ]
    .concat()
}

fn book_of(pages: usize, page: &str, filtered: bool) -> Vec<u8> {
    let text = if filtered {
        [text(page), vec![1], text(page)].concat()
    } else {
        [text(page), vec![0]].concat()
    };
    let mut book = [
        var_int(1),
        b"t".to_vec(),
        vec![0],
        var_int(1),
        b"a".to_vec(),
    ]
    .concat();
    book.extend([var_int(0), var_int(pages)].concat());
    for _ in 0..pages {
        book.extend_from_slice(&text);
    }
    book.push(0);
    book
}

#[test]
fn a_creative_slot_packet_shares_one_nbt_budget_across_its_stack() {
    let cases = [
        (
            1_048_576,
            creative_slot(CUSTOM_DATA, &byte_array_under_a(1_048_572)),
            true,
        ),
        (
            1_048_576,
            creative_slot(CUSTOM_DATA, &byte_array_under_a(1_048_573)),
            false,
        ),
        (
            2_097_152,
            creative_slot(CONTAINER, &container_of_two(&byte_array_under_a(1_048_572))),
            true,
        ),
        (
            2_097_152,
            creative_slot(CONTAINER, &container_of_two(&byte_array_under_a(1_048_573))),
            false,
        ),
        (
            2_097_152,
            creative_slot(
                WRITTEN_BOOK_CONTENT,
                &book_of(100, &"x".repeat(10_485), false),
            ),
            true,
        ),
        (
            2_097_152,
            creative_slot(
                WRITTEN_BOOK_CONTENT,
                &book_of(100, &"x".repeat(10_486), false),
            ),
            false,
        ),
        (
            2_097_152,
            creative_slot(WRITTEN_BOOK_CONTENT, &book_of(262_145, "", false)),
            false,
        ),
    ];
    for (index, (limit, bytes, passes)) in cases.iter().enumerate() {
        let budget = Budget {
            bytes: *limit,
            tags: 262_144,
        };
        assert_eq!(creative_fits(bytes, budget), *passes, "{index}");
    }
}

fn creative_fits(mut bytes: &[u8], mut budget: Budget) -> bool {
    ServerboundSetCreativeModeSlot::decode(&mut bytes)
        .expect("the packet has the right structure")
        .charge_nbt(&mut budget)
        .is_ok()
}

fn charges_of<'a, P: Packet + Decode<'a>>(mut bytes: &'a [u8]) -> [bool; 2] {
    let packet = P::decode(&mut bytes).expect("the packet has the right structure");
    [4, 3].map(|bytes| {
        packet
            .charge_nbt(&mut Budget {
                bytes,
                tags: 262_144,
            })
            .is_ok()
    })
}

#[test]
fn each_serverbound_packet_with_nbt_is_charged_through_its_table_row() {
    let click = b"\x03a:b\x05\x03\x00\x00\x00\x07";
    let creative = creative_slot(CUSTOM_NAME, &text("ab"));
    let rows = [
        charges_of::<ServerboundCustomClickAction>(click),
        charges_of::<mcrs_minecraft_protocol::configuration::ServerboundCustomClickAction>(click),
        charges_of::<ServerboundSetCreativeModeSlot>(&creative),
    ];
    assert_eq!(rows, [[true, false]; 3]);
}

#[test]
fn a_hostile_creative_packet_of_nested_false_counts_allocates_nothing_large() {
    let mut nbt = [&[9_u8][..], &[9, 0, 0, 0x9c, 0x40].repeat(500)].concat();
    nbt.resize(200_000, 0);
    let bytes = creative_slot(CUSTOM_DATA, &[&[10, 9, 0, 0][..], &nbt[1..]].concat());
    let (read, largest) = mcrs_test_alloc::largest_request(|| {
        ServerboundSetCreativeModeSlot::decode(&mut bytes.as_slice()).is_ok()
    });
    assert!(!read);
    assert!(largest < 1024, "{largest}");
}

fn named_patch(name: Option<&str>, kind: usize, value: &[u8]) -> Vec<u8> {
    match name {
        Some(name) => [
            var_int(2),
            var_int(0),
            var_int(CUSTOM_NAME),
            text(name),
            var_int(kind),
            value.to_vec(),
        ]
        .concat(),
        None => with_component(kind, value),
    }
}

fn shulker_of_books(books: usize, name: Option<&str>) -> Vec<u8> {
    let page = "\u{3042}".repeat(1024);
    let book = [
        vec![1],
        var_int(1),
        var_int(1),
        named_patch(name, WRITTEN_BOOK_CONTENT, &book_of(100, &page, true)),
    ]
    .concat();
    [var_int(books), book.repeat(books)].concat()
}

#[test]
fn a_survival_shulker_of_books_passes_and_a_long_list_is_refused_at_the_default_budget() {
    let thirteen_books = creative_slot(CONTAINER, &shulker_of_books(13, None));
    assert!(
        creative_fits(&thirteen_books, Budget::default()),
        "NBQ-VEC-018"
    );

    let long_list = [
        var_int(1),
        var_int(1),
        with_component(CUSTOM_DATA, &byte_list_under_a(300_000)),
    ]
    .concat();
    assert_eq!(
        WireStack::scan(&mut long_list.as_slice(), &mut Budget::unlimited()),
        Err(WireError::QuotaExceeded),
        "the quota of one component refuses NBQ-VEC-019 with no budget"
    );
    let list = byte_list_under_a(150_000);
    let one_list = creative_slot(CUSTOM_DATA, &list);
    let two_lists = creative_slot(CONTAINER, &container_of_two(&list));
    assert!(creative_fits(&one_list, Budget::default()));
    assert!(!creative_fits(&two_lists, Budget::default()));

    let name = "\u{3042}".repeat(50);
    let full_shulker = [
        var_int(1),
        var_int(1),
        named_patch(Some(&name), CONTAINER, &shulker_of_books(27, Some(&name))),
    ]
    .concat();
    assert_eq!(
        WireStack::scan(&mut full_shulker.as_slice(), &mut Budget::default()).err(),
        None,
        "NBQ-VEC-020"
    );
    let mut one_short = Budget {
        bytes: 33_185_999,
        tags: 262_144,
    };
    assert_eq!(
        WireStack::scan(&mut full_shulker.as_slice(), &mut one_short),
        Err(WireError::QuotaExceeded),
        "the charge of NBQ-VEC-020 is 33 186 000"
    );
}
