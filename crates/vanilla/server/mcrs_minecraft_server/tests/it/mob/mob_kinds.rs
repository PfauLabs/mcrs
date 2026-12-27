use std::collections::BTreeMap;

use bevy_app::App;
use bevy_math::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_mob_ai::MobAiPlugin;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_fixtures::unhex;
use mcrs_minecraft_goals::MobGoals;
use mcrs_minecraft_mob_ai::{AiRules, GoalWorld, MobAi, PlayerRows, Turn};
use mcrs_minecraft_mob_view::{Intents, PathIntent, PathOrder, PathTarget};
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::table::game_clientbound::ClientboundGamePacket as BasePacket;
use mcrs_minecraft_protocol_clientbound::table::game_clientbound::ClientboundGamePacket;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry};
use mcrs_minecraft_resource::rl;
use mcrs_voxel::BlockPos;

use crate::command::commands::load_stone_column_at;
use crate::mob::mob_ai::{run, start_with};
use crate::mob::mob_replication::mob_entities;
use crate::packet_viewer::PacketViewer;
use crate::support::{chats, failed};

const POSE: u8 = 6;
const HEALTH: u8 = 9;
const DEATH_EVENT: i8 = 3;
const POOF_EVENT: i8 = 60;
const FLOOR: f64 = 64.0;
const WALK: f64 = 2.0;

const LAND_MOBS: [(EntityType, f32); 12] = [
    (EntityType::Zombie, 20.0),
    (EntityType::Husk, 20.0),
    (EntityType::Drowned, 20.0),
    (EntityType::Skeleton, 20.0),
    (EntityType::Stray, 20.0),
    (EntityType::Spider, 16.0),
    (EntityType::CaveSpider, 12.0),
    (EntityType::Creeper, 20.0),
    (EntityType::Mooshroom, 10.0),
    (EntityType::PolarBear, 30.0),
    (EntityType::Villager, 20.0),
    (EntityType::IronGolem, 100.0),
];

#[derive(Clone, Default)]
struct Walker {
    ordered: bool,
}

impl MobAi for Walker {
    fn rules(&self) -> &'static AiRules {
        &AiRules {
            idle_reset_range: 0.0,
        }
    }

    fn evaluate<W, P>(&mut self, turn: &Turn<'_, W, P>, _: &mut MobGoals, intents: &mut Intents)
    where
        W: GoalWorld + ?Sized,
        P: PlayerRows + ?Sized,
    {
        if self.ordered {
            return;
        }
        self.ordered = true;
        let start = turn.view.position;
        let target = DVec3::new(start.x, FLOOR, start.z + WALK);
        let mut order = PathOrder::to(PathTarget::Block(BlockPos::from(target)));
        order.reach = 0;
        intents.path = Some(PathIntent::Go(order));
    }
}

fn walker(entity_type: EntityType) -> Option<Walker> {
    LAND_MOBS
        .iter()
        .any(|&(kind, _)| kind == entity_type)
        .then(Walker::default)
}

fn add_walkers(app: &mut App) {
    app.add_dimension_plugin(MobAiPlugin::new(walker, PANIC_CAUSES));
}

#[derive(Debug, PartialEq)]
enum Shown {
    Delimiter,
    Add(EntityType),
    Data(Vec<MetadataEntry<'static>>),
    Attributes,
    Equipment,
    Event(i8),
    Remove,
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
            ClientboundGamePacket::ClientboundEntityEvent(event) => {
                Some(Shown::Event(event.entity_status))
            }
            ClientboundGamePacket::ClientboundRemoveEntities(_) => Some(Shown::Remove),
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
            MetaDataValue::Pose(pose) => MetaDataValue::Pose(pose),
            _ => panic!("only the health and the pose change: {entry:?}"),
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
fn trk_type_006_each_land_mob_is_shown_falls_walks_is_hurt_and_dies() {
    let (mut server, operator) = start_with(add_walkers);
    load_stone_column_at(&mut server, 0, 1);
    let mut viewer = PacketViewer::new();
    show(&mut viewer, server.ticks(operator, 2));

    let rows = LAND_MOBS.iter().zip(
        [2, 7, 12]
            .into_iter()
            .flat_map(|z| [2, 6, 10, 14].map(|x| (x, z))),
    );
    for (&(kind, _), (x, z)) in rows.clone() {
        let line = format!("summon {} {x} 66 {z} {{}}", kind.as_static_str());
        let mut packets = run(&mut server, operator, &line);
        packets.extend(server.ticks(operator, 1));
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

    show(&mut viewer, server.ticks(operator, 100));
    let walked = positions(&mut server);
    assert_eq!(walked.len(), LAND_MOBS.len());
    for (&(kind, _), (x, z)) in rows {
        let target = DVec3::new(f64::from(x) + 0.5, FLOOR, f64::from(z) + 0.5 + WALK);
        let end = walked[&kind];
        assert_eq!(end.y, FLOOR, "{kind:?} lands on the stone");
        assert!(
            end.distance(target) < WALK / 2.0,
            "{kind:?} walks to the target of its AI: {end} is not {target}"
        );
    }

    for (kind, max_health) in LAND_MOBS {
        let victim = format!("@e[type={},limit=1]", kind.as_static_str());
        let hit = format!("damage {victim} 1 minecraft:generic");
        let mut packets = run(&mut server, operator, &hit);
        packets.extend(server.ticks(operator, 5));
        assert_eq!(
            show(&mut viewer, packets),
            [Shown::Data(vec![health_entry(max_health - 1.0)])],
            "{kind:?}"
        );
    }
    for (kind, _) in LAND_MOBS {
        let line = format!("kill @e[type={}]", kind.as_static_str());
        let mut packets = run(&mut server, operator, &line);
        packets.extend(server.ticks(operator, 25));
        assert_eq!(
            show(&mut viewer, packets),
            [
                Shown::Event(DEATH_EVENT),
                Shown::Data(vec![
                    MetadataEntry {
                        index: POSE,
                        value: MetaDataValue::Pose(Pose::Dying),
                    },
                    health_entry(0.0),
                ]),
                Shown::Event(POOF_EVENT),
                Shown::Remove,
            ],
            "DMG-DTH-003: {kind:?}"
        );
    }
    assert_eq!(positions(&mut server), BTreeMap::new());
}

#[test]
fn trk_sum_002_summon_without_a_compound_makes_the_cat_the_wolf_and_the_frog() {
    let (mut server, operator) = start_with(|_| {});
    load_stone_column_at(&mut server, 0, 0);
    let kinds = [EntityType::Cat, EntityType::Frog, EntityType::Wolf];
    for (kind, x) in kinds.into_iter().zip([2, 6, 10]) {
        let line = format!("summon {} {x} 64 4", kind.as_static_str());
        run(&mut server, operator, &line);
    }
    let packets = run(&mut server, operator, "summon minecraft:ghast 14 64 4");
    assert_eq!(
        chats(&packets),
        [failed("commands.summon.failed")],
        "a type without a kind makes no mob"
    );
    server.ticks(operator, 1);
    assert!(positions(&mut server).into_keys().eq(kinds));
}

#[test]
fn trk_sum_008_summon_without_nbt_gives_the_follow_range_bonus_to_a_zombie_but_not_a_cave_spider() {
    let (mut server, operator) = start_with(|_| {});
    load_stone_column_at(&mut server, 0, 0);
    let kinds = [EntityType::CaveSpider, EntityType::Zombie];
    for (kind, x) in kinds.into_iter().zip([2, 6]) {
        let line = format!("summon {} {x} 64 4", kind.as_static_str());
        run(&mut server, operator, &line);
    }
    server.ticks(operator, 1);
    let mobs = mob_entities(&mut server);
    let bonus: BTreeMap<EntityType, bool> = mobs
        .iter()
        .map(|mob| {
            let attributes = server
                .world()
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
        .collect();
    assert_eq!(
        bonus,
        BTreeMap::from([(EntityType::CaveSpider, false), (EntityType::Zombie, true)])
    );
}

fn positions(server: &mut crate::host_app::PlayServer) -> BTreeMap<EntityType, DVec3> {
    mob_entities(server)
        .iter()
        .map(|mob| (mob.entity_type, mob.body.position))
        .collect()
}
