use glam::DVec3;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::FrozenTicks;
use mcrs_minecraft_entity_value::{Sitting, SleepingPosition, SpinAttacking, UsingItem};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityData;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry};
use mcrs_minecraft_protocol_field::entity_data_index::{
    LIVING_FLAG_SPIN_ATTACK, LIVING_FLAG_USING_ITEM, LIVING_FLAGS, SLEEPING_POSITION, TAME_FLAGS,
    TICKS_FROZEN,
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

fn held_after(kind: EntityType, packets: &[&[Entry]]) -> Held {
    let mut client = Client::new();
    client
        .app
        .insert_resource(test_corpus().0.clone())
        .insert_resource(CurrentRegistries::new(test_registries().clone()));
    client.receive(add_entity(ID, kind, DVec3::ZERO, 0.0, 0.0));
    let packets: Vec<_> = packets.iter().map(|entries| data(entries)).collect();
    client.receive_frame(&packets);
    let id = client.entity(ID).expect("the entity was added");
    let entity = client.app.world().entity(id);
    Held {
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

#[test]
fn each_kind_holds_the_values_of_its_own_entries_that_differ_from_the_default() {
    let bed = BlockPos::new(1, 2, 3);
    let sleeping = (
        SLEEPING_POSITION,
        MetaDataValue::OptionalBlockPos(Some(bed)),
    );
    let cases = [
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
            sleeping.clone(),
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
        (EntityType::Pig, byte(TAME_FLAGS, 1), Held::default()),
        (EntityType::Item, sleeping, Held::default()),
        (
            EntityType::Item,
            byte(LIVING_FLAGS, LIVING_FLAG_USING_ITEM),
            Held::default(),
        ),
        (
            EntityType::Pig,
            (TICKS_FROZEN, MetaDataValue::VarInt(VarInt(140))),
            Held::default(),
        ),
        (EntityType::Pig, byte(LIVING_FLAGS, 0), Held::default()),
        (
            EntityType::Pig,
            (LIVING_FLAGS, MetaDataValue::VarInt(VarInt(1))),
            Held::default(),
        ),
        (EntityType::Pig, byte(UNKNOWN_INDEX, 1), Held::default()),
    ];
    for (kind, entry, expected) in cases {
        let held = held_after(kind, &[std::slice::from_ref(&entry)]);
        assert_eq!(held, expected, "{kind:?} {entry:?}");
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
