use std::collections::BTreeMap;

use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use bevy_math::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_core::{Difficulty, WorldDifficulty};
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_fixtures::unhex;
use mcrs_minecraft_protocol::table::game_clientbound::ClientboundGamePacket as BasePacket;
use mcrs_minecraft_protocol_clientbound::table::game_clientbound::ClientboundGamePacket;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry};
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_wire::Decode;

use crate::command::commands::queue_stone_column;
use crate::host_app::PlayServer;
use crate::mob::mob_ai::start_with;
use crate::mob::mob_replication::mobs_in;
use crate::packet_viewer::PacketViewer;
use crate::support::{chats, failed};
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_wire::Bounded;

const HEALTH: u8 = 9;
const FLOOR: f64 = 64.0;

const LAND_MOBS: [EntityType; 12] = [
    EntityType::Zombie,
    EntityType::Husk,
    EntityType::Drowned,
    EntityType::Skeleton,
    EntityType::Stray,
    EntityType::Spider,
    EntityType::CaveSpider,
    EntityType::Creeper,
    EntityType::Mooshroom,
    EntityType::PolarBear,
    EntityType::Villager,
    EntityType::IronGolem,
];

#[derive(Debug, PartialEq)]
enum Shown {
    Delimiter,
    Add(EntityType),
    Data(Vec<MetadataEntry<'static>>),
    Attributes,
    Equipment,
}

fn show(viewer: &mut PacketViewer, payloads: Vec<PacketPayload>) -> Vec<Shown> {
    let mut shown = Vec::new();
    let replicated = payloads
        .into_iter()
        .filter(|data| matches!(data, PacketPayload::Replication(_)));
    viewer.receive(replicated, |packet| {
        shown.extend(match packet {
            ClientboundGamePacket::Base(BasePacket::ClientboundBundleDelimiter(_)) => {
                Some(Shown::Delimiter)
            }
            ClientboundGamePacket::ClientboundAddEntity(add) => Some(Shown::Add(add.kind)),
            ClientboundGamePacket::ClientboundSetEntityData(data) => {
                let entries = data.metadata.0.iter().map(shown_entry);
                Some(Shown::Data(entries.collect()))
            }
            ClientboundGamePacket::ClientboundUpdateAttributes(_) => Some(Shown::Attributes),
            ClientboundGamePacket::ClientboundSetEquipment(_) => Some(Shown::Equipment),
            _ => None,
        });
    });
    shown
}

fn recorded_data(kind: EntityType) -> Vec<MetadataEntry<'static>> {
    let recorded: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../../../tools/vanilla-server/experiments/land-mobs/record/land_mobs.json"
    ))
    .expect("the recording is JSON");
    let data = &recorded[kind.as_static_str()]["bundle"]["entity_data"];
    let [data] = data.as_array().expect("a list").as_slice() else {
        panic!("one set_entity_data in the bundle of {kind:?}: {data}");
    };
    let bytes = unhex(data.as_str().expect("hex text"));
    let metadata = Metadata::decode(&mut bytes.as_slice()).expect("the entity data decode");
    metadata.0.iter().map(shown_entry).collect()
}

fn shown_entry(entry: &MetadataEntry<'_>) -> MetadataEntry<'static> {
    MetadataEntry {
        index: entry.index,
        value: match entry.value {
            MetaDataValue::Float(value) => MetaDataValue::Float(value),
            _ => panic!("only the health changes: {entry:?}"),
        },
    }
}

fn health_entry(health: f32) -> MetadataEntry<'static> {
    MetadataEntry {
        index: HEALTH,
        value: MetaDataValue::Float(health),
    }
}

#[test]
fn trk_type_006_each_land_mob_is_shown_falls_and_is_hurt() {
    let (mut server, operator) = start_with(|_| {});
    queue_stone_column(&server, 0, 1);
    let mut viewer = PacketViewer::new();
    show(&mut viewer, server.ticks(operator, 2));

    let rows = LAND_MOBS.iter().zip(
        [2, 7, 12]
            .into_iter()
            .flat_map(|z| [2, 6, 10, 14].map(|x| (x, z))),
    );
    for (&kind, (x, z)) in rows.clone() {
        let line = format!("summon {} {x} 66 {z} {{}}", kind.as_static_str());
        let mut packets = say(&mut server, operator, &line);
        packets.extend(server.ticks(operator, 2));
        assert_eq!(
            show(&mut viewer, packets),
            [
                Shown::Delimiter,
                Shown::Add(kind),
                Shown::Data(recorded_data(kind)),
                Shown::Delimiter,
            ],
            "TRK-DATA-015: {kind:?}"
        );
    }

    let (packets, fallen) = server.ticks_to(operator, 100, positions);
    show(&mut viewer, packets);
    assert_eq!(fallen.len(), LAND_MOBS.len());
    for (&kind, _) in rows {
        assert_eq!(fallen[&kind].y, FLOOR, "{kind:?} lands on the stone");
    }

    for kind in LAND_MOBS {
        let recorded = recorded_data(kind);
        let [
            MetadataEntry {
                index: HEALTH,
                value: MetaDataValue::Float(max_health),
            },
        ] = recorded[..]
        else {
            panic!("the recorded data of {kind:?} is its health: {recorded:?}");
        };
        let victim = format!("@e[type={},limit=1]", kind.as_static_str());
        let hit = format!("damage {victim} 1 minecraft:generic");
        let mut packets = say(&mut server, operator, &hit);
        packets.extend(server.ticks(operator, 6));
        assert_eq!(
            show(&mut viewer, packets),
            [Shown::Data(vec![health_entry(max_health - 1.0)])],
            "{kind:?}"
        );
    }
}

#[test]
fn trk_sum_002_summon_without_a_compound_makes_the_cat_the_wolf_and_the_frog() {
    let (mut server, operator) = start_with(|app| {
        app.insert_resource(WorldDifficulty::new(Difficulty::Peaceful));
    });
    queue_stone_column(&server, 0, 0);
    let kinds = [EntityType::Cat, EntityType::Frog, EntityType::Wolf];
    for (kind, x) in kinds.into_iter().zip([2, 6, 10]) {
        let line = format!("summon {} {x} 64 4", kind.as_static_str());
        say(&mut server, operator, &line);
    }
    let mut packets = say(&mut server, operator, "summon minecraft:horse 14 64 4");
    packets.extend(server.ticks(operator, 2));
    assert_eq!(
        chats(&packets),
        [failed("commands.summon.failed")],
        "a type without a kind makes no mob"
    );
    let mut packets = say(&mut server, operator, "summon minecraft:creeper 14 64 4");
    packets.extend(server.ticks(operator, 2));
    assert_eq!(
        chats(&packets),
        [failed("commands.summon.failed.peaceful")],
        "a peaceful world makes no monster"
    );
    let (_, found) = server.ticks_to(operator, 1, positions);
    assert!(found.into_keys().eq(kinds));
}

#[test]
fn trk_life_006_a_world_that_turns_peaceful_removes_a_named_persistent_zombie_but_not_a_pig() {
    let (mut server, operator) = start_with(|_| {});
    queue_stone_column(&server, 0, 0);
    say(
        &mut server,
        operator,
        r#"summon minecraft:zombie 2 64 4 {PersistenceRequired:1b,CustomName:"Bob"}"#,
    );
    say(&mut server, operator, "summon minecraft:pig 6 64 4");
    let (_, found) = server.ticks_to(operator, 2, positions);
    assert!(found.into_keys().eq([EntityType::Pig, EntityType::Zombie]));

    server
        .app
        .insert_resource(WorldDifficulty::new(Difficulty::Peaceful));
    let (_, found) = server.ticks_to(operator, 2, positions);

    assert!(found.into_keys().eq([EntityType::Pig]));
}

#[test]
fn trk_sum_008_summon_without_nbt_gives_the_follow_range_bonus_to_a_zombie_but_not_a_cave_spider() {
    let (mut server, operator) = start_with(|_| {});
    queue_stone_column(&server, 0, 0);
    let kinds = [EntityType::CaveSpider, EntityType::Zombie];
    for (kind, x) in kinds.into_iter().zip([2, 6]) {
        let line = format!("summon {} {x} 64 4", kind.as_static_str());
        say(&mut server, operator, &line);
    }
    let (_, bonus) = server.ticks_to(operator, 1, |world| {
        mobs_in(world)
            .iter()
            .map(|mob| {
                let attributes = world
                    .get::<Attributes>(mob.entity)
                    .expect("a mob has attributes");
                let instance = attributes
                    .instances()
                    .set()
                    .instance(Attribute::FollowRange);
                let has_bonus = instance.is_some_and(|instance| {
                    instance
                        .modifiers()
                        .iter()
                        .any(|modifier| modifier.id() == rl!("minecraft:random_spawn_bonus"))
                });
                (mob.entity_type, has_bonus)
            })
            .collect::<BTreeMap<EntityType, bool>>()
    });
    assert_eq!(
        bonus,
        BTreeMap::from([(EntityType::CaveSpider, false), (EntityType::Zombie, true)])
    );
}

fn say(server: &mut PlayServer, operator: Entity, line: &str) -> Vec<PacketPayload> {
    server.send(
        operator,
        &ServerboundChatCommand {
            command: Bounded(line),
        },
    )
}

fn positions(world: &mut World) -> BTreeMap<EntityType, DVec3> {
    mobs_in(world)
        .iter()
        .map(|mob| (mob.entity_type, mob.state.position))
        .collect()
}
