use glam::DVec3;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::{
    CustomName, FallFlying, FrozenTicks, Invisible, NameVisible, OnFire, PlayerSprinting, ShiftKey,
    Sitting, SleepingPosition, SpinAttacking, Swimming, UsingItem,
};
use mcrs_minecraft_item::Text;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_shape_codec::write_text;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityData;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry};
use mcrs_minecraft_protocol_field::entity_data_index::{
    AIR_SUPPLY, CUSTOM_NAME, LIVING_FLAG_SPIN_ATTACK, LIVING_FLAG_USING_ITEM, LIVING_FLAGS,
    NAME_VISIBLE, SHARED_FLAG_FALL_FLYING, SHARED_FLAG_INVISIBLE, SHARED_FLAG_ON_FIRE,
    SHARED_FLAG_SHIFT, SHARED_FLAG_SPRINT, SHARED_FLAG_SWIMMING, SHARED_FLAGS, SLEEPING_POSITION,
    TAME_FLAGS, TICKS_FROZEN,
};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::{test_corpus, test_registries};
use mcrs_voxel::BlockPos;

use crate::{Client, add_entity};

const ID: i32 = 5;
const UNKNOWN_INDEX: u8 = 200;

type Entry = (u8, MetaDataValue<'static>);

#[derive(Debug, Default, PartialEq)]
struct Held {
    on_fire: Option<OnFire>,
    shift_key: Option<ShiftKey>,
    sprinting: Option<PlayerSprinting>,
    swimming: Option<Swimming>,
    invisible: Option<Invisible>,
    fall_flying: Option<FallFlying>,
    custom_name: Option<CustomName>,
    name_visible: Option<NameVisible>,
    using_item: Option<UsingItem>,
    spin_attacking: Option<SpinAttacking>,
    sleeping_position: Option<SleepingPosition>,
    sitting: Option<Sitting>,
    frozen_ticks: Option<FrozenTicks>,
}

fn data(entries: &[Entry]) -> ClientboundSetEntityData<'static> {
    ClientboundSetEntityData {
        entity_id: VarInt(ID),
        metadata: Metadata(
            entries
                .iter()
                .cloned()
                .map(|(index, value)| MetadataEntry { index, value })
                .collect(),
        ),
    }
}

fn client_with(kind: EntityType) -> Client {
    let mut client = Client::new();
    client
        .app
        .insert_resource(test_corpus().0.clone())
        .insert_resource(CurrentRegistries::new(test_registries().clone()));
    client.receive(add_entity(ID, kind, DVec3::ZERO, 0.0, 0.0));
    client
}

fn held_after(kind: EntityType, packets: &[&[Entry]]) -> Held {
    let mut client = client_with(kind);
    let packets: Vec<_> = packets.iter().map(|entries| data(entries)).collect();
    client.receive_frame(&packets);
    let id = client.entity(ID).expect("the entity was added");
    let entity = client.app.world().entity(id);
    Held {
        on_fire: entity.get().copied(),
        shift_key: entity.get().copied(),
        sprinting: entity.get().copied(),
        swimming: entity.get().copied(),
        invisible: entity.get().copied(),
        fall_flying: entity.get().copied(),
        custom_name: entity.get().cloned(),
        name_visible: entity.get().copied(),
        using_item: entity.get().copied(),
        spin_attacking: entity.get().copied(),
        sleeping_position: entity.get().copied(),
        sitting: entity.get().copied(),
        frozen_ticks: entity.get().copied(),
    }
}

fn byte(index: u8, flags: u8) -> Entry {
    (index, MetaDataValue::Byte(flags.cast_signed()))
}

fn name(text: Option<&str>) -> Entry {
    let raw = text.map(|text| {
        let mut scratch = Vec::new();
        write_text(&Text::text(text.to_owned()), &NoNames, &mut scratch)
            .expect("the name encodes")
            .into_owned()
    });
    (CUSTOM_NAME, MetaDataValue::OptionalText(raw))
}

#[test]
fn each_kind_holds_the_values_of_its_own_entries_that_differ_from_the_default() {
    let bed = BlockPos::new(1, 2, 3);
    let sleeping = (
        SLEEPING_POSITION,
        MetaDataValue::OptionalBlockPos(Some(bed)),
    );
    let cases = [
        (
            EntityType::Item,
            byte(
                SHARED_FLAGS,
                SHARED_FLAG_ON_FIRE | SHARED_FLAG_SPRINT | SHARED_FLAG_INVISIBLE,
            ),
            Held {
                on_fire: Some(OnFire(true)),
                sprinting: Some(PlayerSprinting(true)),
                invisible: Some(Invisible(true)),
                ..Held::default()
            },
        ),
        (
            EntityType::Pig,
            byte(
                SHARED_FLAGS,
                SHARED_FLAG_SHIFT | SHARED_FLAG_SWIMMING | SHARED_FLAG_FALL_FLYING,
            ),
            Held {
                shift_key: Some(ShiftKey(true)),
                swimming: Some(Swimming(true)),
                fall_flying: Some(FallFlying(true)),
                ..Held::default()
            },
        ),
        (
            EntityType::Pig,
            name(Some("Pig")),
            Held {
                custom_name: Some(CustomName(Some(Text::text("Pig")))),
                ..Held::default()
            },
        ),
        (
            EntityType::Pig,
            (NAME_VISIBLE, MetaDataValue::Boolean(true)),
            Held {
                name_visible: Some(NameVisible(true)),
                ..Held::default()
            },
        ),
        (
            EntityType::Pig,
            byte(LIVING_FLAGS, LIVING_FLAG_USING_ITEM),
            Held {
                using_item: Some(UsingItem(true)),
                ..Held::default()
            },
        ),
        (
            EntityType::Pig,
            byte(LIVING_FLAGS, LIVING_FLAG_SPIN_ATTACK),
            Held {
                spin_attacking: Some(SpinAttacking(true)),
                ..Held::default()
            },
        ),
        (
            EntityType::Pig,
            sleeping,
            Held {
                sleeping_position: Some(SleepingPosition(Some(bed))),
                ..Held::default()
            },
        ),
        (
            EntityType::Cat,
            byte(TAME_FLAGS, 1),
            Held {
                sitting: Some(Sitting(true)),
                ..Held::default()
            },
        ),
    ];
    for (kind, entry, expected) in cases {
        let held = held_after(kind, &[std::slice::from_ref(&entry)]);
        assert_eq!(held, expected, "{kind:?} {entry:?}");
    }
}

#[test]
fn a_default_a_wrong_type_or_an_entry_of_another_kind_adds_no_component() {
    let sleeping = MetaDataValue::OptionalBlockPos(Some(BlockPos::new(1, 2, 3)));
    let cases = [
        (EntityType::Pig, name(None)),
        (EntityType::Pig, byte(TAME_FLAGS, 1)),
        (EntityType::Item, (SLEEPING_POSITION, sleeping)),
        (EntityType::Item, byte(LIVING_FLAGS, LIVING_FLAG_USING_ITEM)),
        (
            EntityType::Pig,
            (TICKS_FROZEN, MetaDataValue::VarInt(VarInt(140))),
        ),
        (EntityType::Pig, byte(LIVING_FLAGS, 0)),
        (
            EntityType::Pig,
            (LIVING_FLAGS, MetaDataValue::VarInt(VarInt(1))),
        ),
        (EntityType::Pig, byte(UNKNOWN_INDEX, 1)),
    ];
    for (kind, entry) in cases {
        let held = held_after(kind, &[std::slice::from_ref(&entry)]);
        assert_eq!(held, Held::default(), "{kind:?} {entry:?}");
    }
}

#[test]
fn a_later_packet_of_a_frame_sees_the_values_of_the_former_one() {
    let flags = |flags| byte(LIVING_FLAGS, flags);
    let using = LIVING_FLAG_USING_ITEM;
    let expected = |using_item| Held {
        using_item: Some(UsingItem(using_item)),
        ..Held::default()
    };
    for (packets, using_item) in [
        ([&[flags(using)][..], &[flags(0)]], false),
        ([&[flags(using), flags(0)][..], &[flags(using)]], true),
        ([&[flags(0)][..], &[flags(0), flags(using)]], true),
    ] {
        let held = held_after(EntityType::Pig, &packets);
        assert_eq!(held, expected(using_item), "{packets:?}");
    }
}

#[test]
fn a_removed_name_clears_the_name() {
    let held = held_after(EntityType::Pig, &[&[name(Some("Pig"))], &[name(None)]]);
    let expected = Held {
        custom_name: Some(CustomName(None)),
        ..Held::default()
    };
    assert_eq!(held, expected);
}

#[test]
fn a_packet_with_only_the_air_supply_changes_no_component() {
    let mut client = client_with(EntityType::Pig);
    client.receive(data(&[byte(SHARED_FLAGS, SHARED_FLAG_ON_FIRE)]));
    let id = client.entity(ID).expect("the entity was added");
    let changes = |client: &Client| {
        let entity = client.app.world().entity(id);
        let components = entity.archetype().components().iter();
        components
            .map(|&component| entity.get_change_ticks_by_id(component).unwrap().changed)
            .collect::<Vec<_>>()
    };
    let before = changes(&client);
    client.receive(data(&[(AIR_SUPPLY, MetaDataValue::VarInt(VarInt(100)))]));
    assert_eq!(changes(&client), before);
}
