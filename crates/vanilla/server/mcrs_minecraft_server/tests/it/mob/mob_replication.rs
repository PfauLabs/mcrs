use std::path::Path;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::system::{Command, RunSystemOnce};
use bevy_math::DVec3;
use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_collision_shape::Aabb;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, DimensionLabel};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_motion::{Kinematics, entity_dimensions};
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_entity_query::NearbyEntities;
use mcrs_minecraft_engine_health::{Died, RespawnRequest};
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob_attributes::AttributeEdit;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_player_death::{DeathMessage, PlayerDeathSet};
use mcrs_minecraft_engine_player_state::{EntityTeleportRequest, player_network_id};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::{PersistedRegistry, PersistedSnapshot};
use mcrs_minecraft_entity_attribute::{InstanceEdit, InstanceModifier, ModifierKind};
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_lang::Language;
use mcrs_minecraft_motion_state::{BodyState, OnGround, Transform, Velocity};
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol::table::game_clientbound::ClientboundGamePacket as BasePacket;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::KeptPlayerData;
use mcrs_minecraft_protocol_clientbound::clientbound::{PositionPath, VecDelta};
use mcrs_minecraft_protocol_clientbound::table::game_clientbound::ClientboundGamePacket;
use mcrs_minecraft_protocol_field::entity::MetaDataValue;
use mcrs_minecraft_protocol_field::position_delta;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_replication::wire_id;
use mcrs_minecraft_save::PlayerDat;
use mcrs_minecraft_server::{VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin};
use mcrs_minecraft_text::{Text as WireText, TextContent, TranslateArg};
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_wire::Bounded;

use crate::command::commands::queue_stone_column;
use crate::host_app::{self, Arrival, Kill, PlayServer, health_updates, kills, player_of, sent_to};
use crate::mob::item_summon;
use crate::packet_viewer::PacketViewer;
use crate::support::{chats, game_mode_of};

const OPERATOR: Uuid = Uuid::from_u128(1);
const WATCHER: Uuid = Uuid::from_u128(2);

#[derive(Debug, PartialEq)]
enum Seen {
    Delimiter,
    Add {
        id: i32,
        kind: EntityType,
        uuid: Uuid,
        pos: DVec3,
    },
    Data {
        id: i32,
        health: Option<f32>,
    },
    Attributes {
        id: i32,
        entries: Vec<SeenEntry>,
    },
    Move {
        id: i32,
    },
    Sync {
        id: i32,
        on_ground: bool,
    },
    Motion {
        id: i32,
    },
    Event {
        id: i32,
        event: i8,
    },
    Hurt {
        id: i32,
    },
    Dying {
        id: i32,
        health: Option<f32>,
    },
    Remove {
        ids: Vec<i32>,
    },
}

#[derive(Debug, PartialEq)]
struct SeenEntry {
    attribute: Attribute,
    base: f64,
    modifiers: Vec<String>,
}

struct Viewer {
    packets: PacketViewer,
    seen: Vec<Seen>,
    positions: Vec<(i32, DVec3)>,
}

impl Viewer {
    fn new() -> Self {
        Self {
            packets: PacketViewer::new(),
            seen: Vec::new(),
            positions: Vec::new(),
        }
    }

    fn receive(&mut self, payloads: Vec<PacketPayload>) {
        let replicated = payloads
            .into_iter()
            .filter(|data| matches!(data, PacketPayload::Replication(_)));
        self.packets.receive(replicated, |packet| {
            self.seen.extend(Seen::of(packet, &mut self.positions));
        });
    }
}

impl Seen {
    fn of(packet: ClientboundGamePacket<'_>, positions: &mut Vec<(i32, DVec3)>) -> Option<Self> {
        Some(match packet {
            ClientboundGamePacket::Base(BasePacket::ClientboundBundleDelimiter(_)) => {
                Seen::Delimiter
            }
            ClientboundGamePacket::ClientboundAddEntity(add) => {
                positions.push((add.id.0, add.pos));
                Seen::Add {
                    id: add.id.0,
                    kind: add.kind,
                    uuid: add.uuid,
                    pos: add.pos,
                }
            }
            ClientboundGamePacket::ClientboundSetEntityData(data) => {
                let id = data.entity_id.0;
                let health = data.metadata.0.iter().find_map(|entry| match entry.value {
                    MetaDataValue::Float(health) if entry.index == 9 => Some(health),
                    _ => None,
                });
                let dying = data
                    .metadata
                    .0
                    .iter()
                    .any(|entry| matches!(entry.value, MetaDataValue::Pose(Pose::Dying)));
                if dying {
                    Seen::Dying { id, health }
                } else {
                    Seen::Data { id, health }
                }
            }
            ClientboundGamePacket::ClientboundEntityEvent(event) => Seen::Event {
                id: event.entity_id,
                event: event.entity_status,
            },
            ClientboundGamePacket::ClientboundDamageEvent(event) => Seen::Hurt {
                id: event.entity_id.0,
            },
            ClientboundGamePacket::ClientboundRemoveEntities(remove) => {
                let ids: Vec<i32> = remove.entity_ids.iter().map(|id| id.0).collect();
                positions.retain(|(id, _)| !ids.contains(id));
                Seen::Remove { ids }
            }
            ClientboundGamePacket::ClientboundUpdateAttributes(update) => Seen::Attributes {
                id: update.entity_id.0,
                entries: update
                    .attributes
                    .iter()
                    .map(|entry| SeenEntry {
                        attribute: entry
                            .attribute
                            .resolve()
                            .expect("the server sends known ids"),
                        base: entry.base,
                        modifiers: entry
                            .modifiers
                            .iter()
                            .map(|modifier| modifier.id.to_string())
                            .collect(),
                    })
                    .collect(),
            },
            ClientboundGamePacket::ClientboundMoveEntityPos(step) => {
                follow(positions, step.entity_id.0, &step.delta);
                Seen::Move {
                    id: step.entity_id.0,
                }
            }
            ClientboundGamePacket::ClientboundEntityPositionSync(sync) => {
                let to = match &sync.position {
                    PositionPath::Linear(to) => *to,
                    PositionPath::Stepped { steps, .. } => steps.last().unwrap().position,
                };
                place(positions, sync.entity_id.0, to);
                Seen::Sync {
                    id: sync.entity_id.0,
                    on_ground: sync.on_ground,
                }
            }
            ClientboundGamePacket::ClientboundSetEntityMotion(motion) => Seen::Motion {
                id: motion.entity_id.0,
            },
            _ => return None,
        })
    }
}

fn place(positions: &mut [(i32, DVec3)], id: i32, to: DVec3) {
    if let Some((_, at)) = positions.iter_mut().find(|(seen, _)| *seen == id) {
        *at = to;
    }
}

fn follow(positions: &mut [(i32, DVec3)], id: i32, delta: &VecDelta) {
    let steps: Vec<[i16; 3]> = match delta {
        VecDelta::Linear(delta) => vec![*delta],
        VecDelta::Stepped { steps, .. } => steps.iter().map(|step| step.delta).collect(),
    };
    if let Some((_, at)) = positions.iter_mut().find(|(seen, _)| *seen == id) {
        for delta in steps {
            *at = position_delta::decode(*at, delta);
        }
    }
}

fn start() -> PlayServer {
    let mut app = host_app::make_host_app();
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins(VanillaEntityPhysicsPlugin);
    PlayServer::start(app, &[(OPERATOR, 2)], 0)
}

pub(crate) struct MobEntity {
    pub(crate) entity: Entity,
    pub(crate) id: EntityId,
    pub(crate) state: BodyState,
    pub(crate) key: EntityUuid,
    pub(crate) entity_type: EntityType,
}

pub(crate) fn mobs_in(world: &mut World) -> Vec<MobEntity> {
    let mut mobs: Vec<MobEntity> = world
        .query_filtered::<(Entity, &MotionId, Kinematics, &EntityUuid, &EntityType), With<Mob>>()
        .iter(world)
        .map(|(entity, id, state, &key, &entity_type)| MobEntity {
            entity,
            id: id.0,
            state: state.state(),
            key,
            entity_type,
        })
        .collect();
    mobs.sort_by_key(|mob| mob.id);
    mobs
}

fn pig_rows(mobs: &[MobEntity]) -> Vec<DVec3> {
    mobs.iter().map(|mob| mob.state.position).collect()
}

#[test]
fn a_summoned_pig_is_shown_edited_hurt_and_killed() {
    trk_spn_001_summoned_pig_reaches_viewer_as_one_bundle_and_falls();
    atr_net_003_a_changed_instance_of_a_tracked_mob_reaches_its_viewer_once();
    cmd_kill_summoned_pigs_are_found_hurt_killed_and_removed_after_their_death_time();
    a_hit_in_the_cooldown_sends_the_lower_health_of_a_resting_pig();
}

fn trk_spn_001_summoned_pig_reaches_viewer_as_one_bundle_and_falls() {
    let mut server = start();
    queue_stone_column(&server, 0, 0);
    let (operator, _) = server.join(OPERATOR, "op");
    let mut viewer = Viewer::new();
    viewer.receive(server.ticks(operator, 2));

    let replies = server.send(
        operator,
        &ServerboundChatCommand {
            command: Bounded("summon minecraft:pig 4 70 4"),
        },
    );
    let message = chats(&replies).pop().expect("the summon replies");
    let TextContent::Translate { translate, .. } = &message.content else {
        panic!("a translated reply: {message:?}");
    };
    assert_eq!(translate, "commands.summon.success");
    viewer.receive(replies);
    let (packets, mobs) = server.ticks_to(operator, 60, mobs_in);
    viewer.receive(packets);
    assert_eq!(mobs.len(), 1, "one summon makes one mob");
    let id = wire_id(mobs[0].id).0;
    let uuid = Uuid::from_u128(mobs[0].key.as_u128());
    assert_eq!(
        viewer.seen.get(..4),
        Some(
            &[
                Seen::Delimiter,
                Seen::Add {
                    id,
                    kind: EntityType::Pig,
                    uuid,
                    pos: DVec3::new(4.5, 70.0, 4.5),
                },
                Seen::Data {
                    id,
                    health: Some(10.0)
                },
                Seen::Delimiter,
            ][..]
        ),
        "{:#?}",
        viewer.seen
    );
    assert!(
        viewer.seen.contains(&Seen::Sync {
            id,
            on_ground: true
        }),
        "the landing sends the absolute position with the ground flag"
    );
    let rows = pig_rows(&mobs);
    assert_eq!(
        rows,
        [DVec3::new(4.5, 64.0, 4.5)],
        "the pig lies on the stone"
    );
    assert_eq!(
        viewer.positions,
        [(id, rows[0])],
        "the client shows the row"
    );
}

fn atr_net_003_a_changed_instance_of_a_tracked_mob_reaches_its_viewer_once() {
    let mut app = host_app::make_host_app();
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins((VanillaEntityPhysicsPlugin, VanillaEntityAttributesPlugin));
    let mut server = PlayServer::start(app, &[(OPERATOR, 2)], 0);
    queue_stone_column(&server, 0, 0);
    let (operator, _) = server.join(OPERATOR, "op");
    let mut viewer = Viewer::new();
    viewer.receive(server.ticks(operator, 2));
    run(
        &mut server,
        operator,
        &mut viewer,
        "summon minecraft:pig 4 64 4",
    );
    let (packets, mobs) = server.ticks_to(operator, 5, mobs_in);
    viewer.receive(packets);
    let pig = &mobs[0];
    let (entity, id) = (pig.entity, wire_id(pig.id).0);
    let attribute_updates = |viewer: &mut Viewer| -> Vec<Seen> {
        viewer
            .seen
            .drain(..)
            .filter(|seen| matches!(seen, Seen::Attributes { .. }))
            .collect()
    };
    let slow = |attribute| {
        AttributeEdit::instance(
            entity,
            attribute,
            InstanceEdit::Put(InstanceModifier::new(
                "test:slow".parse().unwrap(),
                -0.5,
                ModifierOperation::AddMultipliedTotal,
                ModifierKind::Permanent,
            )),
        )
    };
    assert_eq!(
        attribute_updates(&mut viewer),
        [],
        "a pig of its type has no entry"
    );

    let speed = slow(Attribute::MovementSpeed);
    server.at_tick_start(move |world| world.trigger(speed));
    viewer.receive(server.ticks(operator, 3));
    assert_eq!(
        attribute_updates(&mut viewer),
        [Seen::Attributes {
            id,
            entries: vec![SeenEntry {
                attribute: Attribute::MovementSpeed,
                base: 0.25,
                modifiers: vec!["test:slow".into()],
            }],
        }],
        "the next update holds the entry"
    );
    viewer.receive(server.ticks(operator, 10));
    assert_eq!(attribute_updates(&mut viewer), [], "the entry goes once");

    let follow_range = slow(Attribute::FollowRange);
    server.at_tick_start(move |world| world.trigger(follow_range));
    let (packets, instances) = server.ticks_to(operator, 10, move |world| {
        world
            .get::<Attributes>(entity)
            .map(|attributes| attributes.instances().set().instances().count())
    });
    viewer.receive(packets);
    assert_eq!(instances, Some(2), "the edit of follow_range applies");
    assert_eq!(
        attribute_updates(&mut viewer),
        [],
        "follow_range is not syncable"
    );
}

fn translated(message: &Text<Named>) -> (String, Vec<String>) {
    let TextContent::Translate {
        translate, with, ..
    } = &crate::support::unwrapped(message).content
    else {
        panic!("a translated message: {message:?}");
    };
    let args = with
        .iter()
        .map(|arg| match arg {
            TranslateArg::Text(text) => {
                mcrs_minecraft_text_flatten::plain_text(&Language::default(), text)
            }
            TranslateArg::Number(number) => format!("{number:?}"),
            TranslateArg::Bool(value) => value.to_string(),
        })
        .collect();
    (translate.to_string(), args)
}

fn run(
    server: &mut PlayServer,
    operator: Entity,
    viewer: &mut Viewer,
    line: &str,
) -> (String, Vec<String>) {
    run_to(server, operator, viewer, line, |_| ()).0
}

fn run_to<R: Send + 'static>(
    server: &mut PlayServer,
    operator: Entity,
    viewer: &mut Viewer,
    line: &str,
    job: impl FnOnce(&mut World) -> R + Send + 'static,
) -> ((String, Vec<String>), R) {
    let (packets, answer) = server.send_to(
        operator,
        &ServerboundChatCommand {
            command: Bounded(line),
        },
        job,
    );
    let reply = chats(&packets)
        .pop()
        .unwrap_or_else(|| panic!("{line} replies"));
    viewer.receive(packets);
    (translated(&reply), answer)
}

fn cmd_kill_summoned_pigs_are_found_hurt_killed_and_removed_after_their_death_time() {
    let mut server = start();
    queue_stone_column(&server, 0, 0);
    let (operator, _) = server.join(OPERATOR, "op");
    let mut viewer = Viewer::new();
    viewer.receive(server.ticks(operator, 2));
    for (index, x) in [2, 4, 6].into_iter().enumerate() {
        let line = format!(
            "summon minecraft:pig {x} 64 4 {{UUID:[I;7168627,0,0,{index}],CustomName:\"mbs{index}\",Tags:[\"bench\"]}}"
        );
        let (key, args) = run(&mut server, operator, &mut viewer, &line);
        assert_eq!(
            (key.as_str(), args),
            ("commands.summon.success", vec![format!("mbs{index}")]),
            "{line}"
        );
    }
    viewer.receive(server.ticks(operator, 5));

    assert_eq!(
        run(
            &mut server,
            operator,
            &mut viewer,
            "execute if entity @e[type=minecraft:pig,tag=bench]"
        ),
        (
            "commands.execute.conditional.pass_count".into(),
            vec!["3".into()]
        )
    );
    let (key, args) = run(
        &mut server,
        operator,
        &mut viewer,
        "data get entity @e[name=mbs1,limit=1] Pos",
    );
    assert_eq!(
        (key.as_str(), args[0].as_str()),
        ("commands.data.entity.query", "mbs1")
    );
    assert_eq!(args[1], "[4.5d, 64.0d, 4.5d]");
    let (_, args) = run(
        &mut server,
        operator,
        &mut viewer,
        "data get entity 006d6273-0000-0000-0000-000000000002 Pos",
    );
    assert_eq!(
        args,
        ["mbs2", "[6.5d, 64.0d, 4.5d]"],
        "a UUID target finds the mob"
    );
    let (key, _) = run(
        &mut server,
        operator,
        &mut viewer,
        "summon minecraft:pig 8 64 4 {UUID:[I;7168627,0,0,2]}",
    );
    assert_eq!(key, "commands.summon.failed.uuid");

    let (key, _) = run(
        &mut server,
        operator,
        &mut viewer,
        "execute as @e[type=minecraft:pig,name=mbs0] run damage @s 0 minecraft:cactus",
    );
    assert_eq!(key, "commands.damage.success");
    let (key, _) = run(
        &mut server,
        operator,
        &mut viewer,
        "damage 006d6273-0000-0000-0000-000000000000 0 minecraft:cactus",
    );
    assert_eq!(
        key, "commands.damage.invulnerable",
        "the cooldown rejects a second hit of 0"
    );

    let (key, args) = run(
        &mut server,
        operator,
        &mut viewer,
        "kill @e[type=minecraft:pig]",
    );
    assert_eq!(
        (key.as_str(), args),
        ("commands.kill.success.multiple", vec!["Int(3)".to_owned()])
    );
    let (key, _) = run(
        &mut server,
        operator,
        &mut viewer,
        "execute if entity @e[type=minecraft:pig]",
    );
    assert_eq!(
        key, "commands.execute.conditional.fail",
        "a dying pig is not selected"
    );
    let (packets, mobs) = server.ticks_to(operator, 25, mobs_in);
    viewer.receive(packets);

    assert_eq!(mobs.len(), 0, "the pigs left the world");
    assert!(pig_rows(&mobs).is_empty(), "and their rows");
    assert_each_death_in_order(&viewer);
}

fn a_hit_in_the_cooldown_sends_the_lower_health_of_a_resting_pig() {
    let mut server = start();
    queue_stone_column(&server, 0, 0);
    let (operator, _) = server.join(OPERATOR, "op");
    let mut viewer = Viewer::new();
    viewer.receive(server.ticks(operator, 2));
    let (key, _) = run(
        &mut server,
        operator,
        &mut viewer,
        "summon minecraft:pig 4 64 4 {NoAI:1b}",
    );
    assert_eq!(key, "commands.summon.success");
    viewer.receive(server.ticks(operator, 5));
    let id = viewer
        .seen
        .iter()
        .find_map(|seen| match seen {
            Seen::Add { id, .. } => Some(*id),
            _ => None,
        })
        .expect("the viewer sees the pig");

    for line in [
        "damage @e[type=minecraft:pig,limit=1] 1 minecraft:cactus",
        "damage @e[type=minecraft:pig,limit=1] 3 minecraft:cactus",
    ] {
        let (key, _) = run(&mut server, operator, &mut viewer, line);
        assert_eq!(key, "commands.damage.success", "{line}");
    }
    viewer.receive(server.ticks(operator, 2));

    let hurts = viewer
        .seen
        .iter()
        .filter(|seen| **seen == Seen::Hurt { id })
        .count();
    assert_eq!(hurts, 1, "only the first hit sends damage_event");
    let healths: Vec<f32> = viewer
        .seen
        .iter()
        .filter_map(|seen| match seen {
            Seen::Data {
                id: seen,
                health: Some(health),
            } if *seen == id => Some(*health),
            _ => None,
        })
        .collect();
    assert_eq!(healths.last(), Some(&7.0), "{healths:?}");
}

fn assert_each_death_in_order(viewer: &Viewer) {
    let ids: Vec<i32> = viewer
        .seen
        .iter()
        .filter_map(|seen| match seen {
            Seen::Add { id, .. } => Some(*id),
            _ => None,
        })
        .collect();
    let hurt = ids[0];
    assert!(
        viewer.seen.contains(&Seen::Hurt { id: hurt }),
        "the hit sends damage_event"
    );
    for &id in &ids {
        let died = viewer
            .seen
            .iter()
            .position(|seen| *seen == Seen::Event { id, event: 3 });
        let dying = viewer.seen.iter().position(|seen| {
            *seen
                == Seen::Dying {
                    id,
                    health: Some(0.0),
                }
        });
        let poof = viewer
            .seen
            .iter()
            .position(|seen| *seen == Seen::Event { id, event: 60 });
        let removed = viewer
            .seen
            .iter()
            .position(|seen| matches!(seen, Seen::Remove { ids } if ids.contains(&id)));
        assert!(
            died < dying && dying < poof && poof < removed && died.is_some(),
            "{id}: the death event, the dying pose, the smoke, then the removal: {:?}",
            [died, dying, poof, removed]
        );
    }
    assert!(viewer.positions.is_empty(), "the client holds no pig");
}

#[derive(Clone, Copy)]
enum Move {
    Walk,
    Teleport(DVec3),
    Stay,
}

#[test]
fn a_search_finds_each_entity_through_the_section_that_holds_it() {
    let mut server = item_summon::start();
    queue_stone_column(&server, 0, 0);
    queue_stone_column(&server, 1, 0);
    let (operator, _) = server.join(OPERATOR, "op");
    let mut viewer = Viewer::new();
    viewer.receive(server.ticks(operator, 2));
    let at = |x: f64, y: f64, z: f64| Aabb::of_entity(DVec3::new(x, y, z), 0.2, 0.2);
    let cases = [
        (
            "a mob that walks over a section border",
            EntityType::Pig,
            "summon minecraft:pig 15.7 64 2.5",
            Move::Walk,
            at(16.9, 64.0, 2.5),
            at(4.0, 64.0, 2.5),
        ),
        (
            "a mob that is searched in the tick of its teleport",
            EntityType::Pig,
            "summon minecraft:pig 4.5 64 5.5",
            Move::Teleport(DVec3::new(24.5, 64.0, 5.5)),
            at(24.5, 64.0, 5.5),
            at(4.5, 64.0, 5.5),
        ),
        (
            "a mob whose box overlaps from the next section",
            EntityType::Pig,
            "summon minecraft:pig 15.8 64 8.5",
            Move::Stay,
            at(16.15, 64.0, 8.5),
            at(24.0, 64.0, 8.5),
        ),
        (
            "a mob above the world",
            EntityType::Pig,
            "summon minecraft:pig 4.5 64 11.5",
            Move::Teleport(DVec3::new(24.5, 1000.0, 11.5)),
            at(24.5, 1000.0, 11.5),
            at(4.5, 1000.0, 11.5),
        ),
        (
            "an item",
            EntityType::Item,
            "summon minecraft:item 4.5 64 14.5 {Item:{id:\"minecraft:stone\",count:1}}",
            Move::Stay,
            at(4.5, 64.0, 14.5),
            at(24.5, 64.0, 14.5),
        ),
    ];
    for (case, kind, summon, movement, near, far) in cases {
        let before = server.at_tick_start(move |world| entities_of(world, kind));
        let (key, _) = run(&mut server, operator, &mut viewer, summon);
        assert_eq!(key, "commands.summon.success", "{case}");
        let before = before.take().expect("the dimension ran its tick");
        let teleport = match movement {
            Move::Teleport(position) => Some(Transform::default().with_translation(position)),
            Move::Walk | Move::Stay => None,
        };
        let walks = matches!(movement, Move::Walk);
        let (packets, (entity, outcome, found)) = server.ticks_to(operator, 1, move |world| {
            let added: Vec<Entity> = entities_of(world, kind)
                .into_iter()
                .filter(|entity| !before.contains(entity))
                .collect();
            let [entity] = added[..] else {
                panic!("{case}: one entity is summoned, not {added:?}");
            };
            let outcome = teleport.map(|to| {
                EntityTeleportRequest::to(entity, to)
                    .apply(world)
                    .map(|place| place.transform)
            });
            let found = (!walks).then(|| [near, far].map(|area| finds(world, area, kind, entity)));
            (entity, outcome, found)
        });
        viewer.receive(packets);
        assert_eq!(outcome, teleport.map(Ok), "{case}");
        let found = found.unwrap_or_else(|| {
            server.at_tick_start(move |world| {
                world
                    .entity_mut(entity)
                    .insert(Velocity(DVec3::new(0.8, 0.0, 0.0)));
            });
            let (packets, found) = server.ticks_to(operator, 3, move |world| {
                [near, far].map(|area| finds(world, area, kind, entity))
            });
            viewer.receive(packets);
            server.freeze();
            found
        });
        assert_eq!(found, [true, false], "{case}");
    }
}

fn finds(world: &mut World, area: Aabb, kind: EntityType, entity: Entity) -> bool {
    world
        .run_system_once(move |entities: NearbyEntities| {
            let mut found = false;
            entities.of_types_near(area, &[kind], |other| found |= other == entity);
            found
        })
        .expect("the search runs")
}

fn entities_of(world: &mut World, kind: EntityType) -> Vec<Entity> {
    world
        .query::<(Entity, &EntityType)>()
        .iter(world)
        .filter_map(|(entity, &other)| (other == kind).then_some(entity))
        .collect()
}

#[test]
fn commands_select_mobs_and_players() {
    execute_as_sorted_entities_forks_players_and_mobs_in_one_order();
    teleport_goes_to_a_mob_and_moves_it();
    kill_of_players_and_mobs_counts_each_victim();
    two_summons_with_one_uuid_in_one_tick_make_one_mob();
}

fn execute_as_sorted_entities_forks_players_and_mobs_in_one_order() {
    let mut server = start();
    queue_stone_column(&server, 0, 0);
    let (operator, _) = server.join(OPERATOR, "op");
    let mut viewer = Viewer::new();
    viewer.receive(server.ticks(operator, 2));
    for (offset, name) in [(2, r#""near""#), (10, r#"{text:"far"}"#)] {
        let line =
            format!("execute at @s run summon minecraft:pig ~{offset} ~ ~ {{CustomName:{name}}}");
        let (key, _) = run(&mut server, operator, &mut viewer, &line);
        assert_eq!(key, "commands.summon.success", "{line}");
    }
    viewer.receive(server.ticks(operator, 1));

    let packets = server.send(
        operator,
        &ServerboundChatCommand {
            command: Bounded("execute at @s positioned ~4 ~ ~ as @e[sort=nearest] run kill @s"),
        },
    );
    let names: Vec<Vec<String>> = chats(&packets)
        .iter()
        .map(|reply| translated(reply).1)
        .collect();
    assert_eq!(
        names,
        [["near"], ["op"], ["far"]],
        "the pig 2 blocks away, the player 4 blocks away, the pig 6 blocks away"
    );
}

fn teleport_goes_to_a_mob_and_moves_it() {
    let mut server = start();
    queue_stone_column(&server, 0, 0);
    let (operator, _) = server.join(OPERATOR, "op");
    let mut viewer = Viewer::new();
    viewer.receive(server.ticks(operator, 2));
    let (key, _) = run(
        &mut server,
        operator,
        &mut viewer,
        "summon minecraft:pig 6 64 4 {CustomName:\"dest\"}",
    );
    assert_eq!(key, "commands.summon.success");
    viewer.receive(server.ticks(operator, 1));

    let (key, args) = run(
        &mut server,
        operator,
        &mut viewer,
        "tp @s @e[type=minecraft:pig,limit=1]",
    );
    assert_eq!(
        (key.as_str(), args),
        (
            "commands.teleport.success.entity.single",
            vec!["op".to_owned(), "dest".to_owned()]
        )
    );

    server.freeze();
    let pig = server.at_tick_start(|world| {
        let pig = mobs_in(world)[0].entity;
        world
            .entity_mut(pig)
            .insert((Velocity(DVec3::new(0.5, -1.0, 0.5)), OnGround(false)));
        pig
    });
    let session = server.session_of(operator).unwrap();
    let ((key, _), (pig, x, moved)) = run_to(
        &mut server,
        operator,
        &mut viewer,
        "tp @e[type=minecraft:pig] ~ 70 8.5",
        move |world| {
            let pig = pig.take().expect("the dimension ran its tick");
            let operator_entity =
                player_of(world, session).expect("the player is in the dimension");
            let operator_x = world.get::<Transform>(operator_entity);
            let x = operator_x.expect("the operator has a place").translation.x;
            let moved = Moved {
                position: world.get::<Transform>(pig).map(|at| at.translation),
                velocity: world.get::<Velocity>(pig).copied(),
                on_ground: world.get::<OnGround>(pig).copied(),
            };
            (pig, x, moved)
        },
    );
    assert_eq!(key, "commands.teleport.success.location.single");
    assert_eq!(
        moved,
        Moved {
            position: Some(DVec3::new(x, 70.0, 8.5)),
            velocity: Some(Velocity(DVec3::new(0.5, 0.0, 0.0))),
            on_ground: Some(OnGround(true)),
        }
    );

    let (key, _) = run(
        &mut server,
        operator,
        &mut viewer,
        "attribute @e[type=minecraft:pig,limit=1] minecraft:scale base set 2",
    );
    assert_eq!(key, "commands.attribute.base_value.set.success");
    let pig_type = entity_dimensions(EntityType::Pig, None).expect("a pig has a size");
    let eyes = 70.0 + 2.0 * f64::from(pig_type.eye_height);
    let ((key, _), turned) = run_to(
        &mut server,
        operator,
        &mut viewer,
        &format!(
            "execute anchored eyes run tp @e[type=minecraft:pig] 8.5 70 8.5 facing 8.5 {eyes} 18.5"
        ),
        move |world| world.get::<Transform>(pig).copied(),
    );
    assert_eq!(key, "commands.teleport.success.location.single");
    let pitch = turned.expect("the pig has a place").rotation.pitch();
    assert!(pitch.abs() < 1e-3, "the scaled eyes look level: {pitch}");
    let (key, _) = run(
        &mut server,
        operator,
        &mut viewer,
        "execute if entity @e[type=minecraft:pig,x=8,y=71,z=8,dx=0,dy=0,dz=0]",
    );
    assert_eq!(
        key, "commands.execute.conditional.pass_count",
        "a volume holds a scaled pig above the height of its type"
    );
}

#[derive(Debug, PartialEq)]
struct Moved {
    position: Option<DVec3>,
    velocity: Option<Velocity>,
    on_ground: Option<OnGround>,
}

#[test]
fn a_player_is_hurt_dies_and_respawns() {
    damage_and_kill_hit_the_source_player();
    damage_sends_the_new_health_to_its_owner_once();
    a_hit_and_the_death_of_a_player_reach_the_player_and_its_viewer();
    a_respawn_request_restores_a_dead_player_and_shows_it_again();
}

fn only_player_health(world: &mut World) -> host_app::HealthView {
    let player = world
        .query_filtered::<Entity, With<Player>>()
        .single(world)
        .expect("one player");
    host_app::health_view(world, player).expect("the player has health")
}

fn damage_and_kill_hit_the_source_player() {
    let mut app = host_app::make_host_app();
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins((VanillaEntityPhysicsPlugin, VanillaEntityAttributesPlugin));
    let mut server = PlayServer::start(app, &[(OPERATOR, 2)], 0);
    queue_stone_column(&server, 0, 0);
    let (operator, _) = server.join(OPERATOR, "op");
    let mut viewer = Viewer::new();
    viewer.receive(server.ticks(operator, 2));
    let mode = server.on_player(operator, game_mode_of);
    let (key, _) = run(&mut server, operator, &mut viewer, "gamemode survival");
    assert_eq!(mode.take(), Some(GameMode::Creative));
    assert_eq!(key, "commands.gamemode.success.self");
    server.ticks(operator, 1);
    let (key, args) = run(&mut server, operator, &mut viewer, "damage @s 4");
    assert_eq!(
        (key.as_str(), args),
        (
            "commands.damage.success",
            vec!["Float(4.0)".to_owned(), "op".to_owned()]
        )
    );
    let (_, health) = server.ticks_to(operator, 1, only_player_health);
    assert_eq!(health.health.health, 16.0);

    let (key, _) = run(&mut server, operator, &mut viewer, "gamemode creative");
    assert_eq!(key, "commands.gamemode.success.self");
    server.ticks(operator, 1);
    let (key, _) = run(&mut server, operator, &mut viewer, "damage @s 6");
    assert_eq!(key, "commands.damage.invulnerable");
    let (_, health) = server.ticks_to(operator, 1, only_player_health);
    assert_eq!(health.health.health, 16.0);

    let (key, _) = run(&mut server, operator, &mut viewer, "kill @s");
    assert_eq!(key, "commands.kill.success.single");
    let (_, health) = server.ticks_to(operator, 1, only_player_health);
    assert!(health.death_time.is_some());
}

fn damage_sends_the_new_health_to_its_owner_once() {
    let mut app = host_app::make_host_app();
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins((VanillaEntityPhysicsPlugin, VanillaEntityAttributesPlugin));
    let mut server = PlayServer::start(app, &[(OPERATOR, 2)], 0);
    queue_stone_column(&server, 0, 0);
    let (operator, mut joined) = server.join(OPERATOR, "op");
    joined.extend(server.ticks(operator, 2));
    let login = joined
        .iter()
        .position(|payload| matches!(payload, PacketPayload::PlayerLogin(_)))
        .expect("the join sends the login");
    let first_health = joined
        .iter()
        .position(|payload| matches!(payload, PacketPayload::SetHealth(_)))
        .expect("the join sends the health");
    assert!(login < first_health, "the health follows the login");
    assert_eq!(health_updates(&joined), vec![20.0]);
    let _ = server.send(
        operator,
        &ServerboundChatCommand {
            command: Bounded("gamemode survival"),
        },
    );
    let _ = server.ticks(operator, 1);

    let mut packets = server.send(
        operator,
        &ServerboundChatCommand {
            command: Bounded("damage @s 4"),
        },
    );
    packets.extend(server.ticks(operator, 1));
    assert_eq!(health_updates(&packets), vec![16.0]);
    assert_eq!(
        health_updates(&server.ticks(operator, 1)),
        Vec::<f32>::new()
    );
}

#[derive(Component)]
struct Described;

const DESCRIBED: &str = "watcher was described";

fn describe_deaths(
    mut died: MessageReader<Died>,
    described: Query<(), With<Described>>,
    mut messages: MessageWriter<DeathMessage>,
) {
    for death in died.read() {
        if described.contains(death.target) {
            messages.write(DeathMessage {
                player: death.target,
                text: WireText::plain(DESCRIBED),
            });
        }
    }
}

fn describe_plugin(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        describe_deaths.in_set(PlayerDeathSet::Describe),
    );
}

fn hurt_animations(packets: &[PacketPayload]) -> Vec<i32> {
    packets
        .iter()
        .filter_map(|payload| match payload {
            PacketPayload::HurtAnimation(packet) => Some(packet.entity_id.0),
            _ => None,
        })
        .collect()
}

fn data_about(packets: &[PacketPayload], id: i32) -> Vec<Seen> {
    let mut viewer = Viewer::new();
    viewer.receive(packets.iter().filter_map(as_record).collect());
    viewer
        .seen
        .into_iter()
        .filter(|seen| match seen {
            Seen::Data { id: subject, .. } | Seen::Dying { id: subject, .. } => *subject == id,
            _ => false,
        })
        .collect()
}

fn as_record(payload: &PacketPayload) -> Option<PacketPayload> {
    match payload {
        PacketPayload::Replication(_) => Some(payload.clone()),
        PacketPayload::OwnEntityState(packet) => {
            let length = u32::try_from(packet.len()).unwrap();
            let record = [&length.to_be_bytes()[..], packet].concat();
            Some(PacketPayload::Replication(vec![record.into()]))
        }
        _ => None,
    }
}

fn seen_about(packets: Vec<PacketPayload>, id: i32) -> Vec<Seen> {
    let mut viewer = Viewer::new();
    viewer.receive(packets);
    viewer
        .seen
        .into_iter()
        .filter(|seen| match seen {
            Seen::Hurt { id: subject } | Seen::Event { id: subject, .. } => *subject == id,
            _ => false,
        })
        .collect()
}

struct Round {
    hurt: Vec<i32>,
    own: Vec<Seen>,
    other: Vec<Seen>,
    deaths: [Vec<Kill>; 2],
    data: [Vec<Seen>; 2],
}

fn run_command(
    server: &mut PlayServer,
    target: Entity,
    [target_session, watcher_session]: [PlayerSession; 2],
    command: &'static str,
) -> Round {
    let id = player_network_id(target_session);
    server.queue(
        target,
        &ServerboundChatCommand {
            command: Bounded(command),
        },
    );
    let raw = server.ticks_all(2);
    let own = sent_to(target_session, raw.clone());
    let other = sent_to(watcher_session, raw);
    Round {
        hurt: hurt_animations(&own),
        deaths: [kills(&own), kills(&other)],
        data: [data_about(&own, id), data_about(&other, id)],
        own: seen_about(own, id),
        other: seen_about(other, id),
    }
}

fn a_hit_and_the_death_of_a_player_reach_the_player_and_its_viewer() {
    let mut app = host_app::make_host_app();
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins((VanillaEntityPhysicsPlugin, VanillaEntityAttributesPlugin));
    app.add_dimension_plugin(describe_plugin);
    let mut server = PlayServer::start(app, &[(OPERATOR, 2)], 0);
    queue_stone_column(&server, 0, 0);
    let (target, _) = server.join(OPERATOR, "op");
    let (watcher, _) = server.join(WATCHER, "watcher");
    let _ = server.ticks_all(5);
    let target_session = server.session_of(target).unwrap();
    let watcher_session = server.session_of(watcher).unwrap();
    let id = player_network_id(target_session);
    let watcher_id = player_network_id(watcher_session);
    server.on_player(watcher, |world, player| {
        world.entity_mut(player).insert(Described);
    });
    let sessions = [target_session, watcher_session];
    let run = |server: &mut PlayServer, command| run_command(server, target, sessions, command);
    let _ = run(&mut server, "gamemode survival");
    let health_entry = |health| Seen::Data {
        id,
        health: Some(health),
    };

    for (command, hurt_animations, health) in [
        ("damage @s 4 minecraft:mob_attack", vec![id], 16.0),
        ("damage @s 4 minecraft:generic", Vec::new(), 12.0),
    ] {
        let _ = server.ticks_all(20);
        let round = run(&mut server, command);
        assert_eq!(
            round.data,
            [vec![health_entry(health)], vec![health_entry(health)]],
            "{command}: the hit player and its viewer get the health entry"
        );
        assert_eq!(
            round.deaths,
            [Vec::new(), Vec::new()],
            "{command}: no kill packet"
        );
        assert_eq!(
            round.hurt, hurt_animations,
            "{command}: hurt animations of the hit player"
        );
        assert_eq!(
            round.own,
            vec![Seen::Hurt { id }],
            "{command}: the hit player gets the damage event"
        );
        assert_eq!(
            round.other,
            vec![Seen::Hurt { id }],
            "{command}: the viewer gets the damage event"
        );
    }

    let _ = server.ticks_all(20);
    let round = run(&mut server, "kill @s");
    let dying = Seen::Dying {
        id,
        health: Some(0.0),
    };
    assert_eq!(
        round.data,
        [vec![health_entry(0.0)], vec![dying]],
        "the death sends one entity data packet: the health to the dying player, the pose too to its viewer"
    );
    assert_eq!(
        round.deaths,
        [
            vec![Kill {
                id,
                message: WireText::default()
            }],
            Vec::new()
        ],
        "only the dying player gets one kill packet, empty without a death message"
    );
    let died = Seen::Event { id, event: 3 };
    assert!(
        !round.own.contains(&died),
        "the dying player is not its own tracker"
    );
    assert_eq!(
        round.other.iter().filter(|seen| **seen == died).count(),
        1,
        "the viewer gets the entity event 3 once"
    );

    assert_eq!(
        run(&mut server, "kill @a").deaths,
        [
            Vec::new(),
            vec![Kill {
                id: watcher_id,
                message: WireText::plain(DESCRIBED)
            }]
        ],
        "a dead player gets no second kill packet; a described death carries its text"
    );

    assert_removed_after_death_and_shown_again(&mut server, target, watcher_session);
    assert_a_player_that_joins_dead_is_hidden(&mut server, watcher_session);
}

fn assert_a_player_that_joins_dead_is_hidden(server: &mut PlayServer, watcher: PlayerSession) {
    let mut dat = PlayerDat::default();
    dat.root.insert("Health", Tag::Float(0.0));
    dat.root.insert("DeathTime", Tag::Short(40));
    let registry = server.app.world().resource::<PersistedRegistry>();
    let file = PersistedSnapshot::from_dat(dat, registry, Path::new("player.dat")).unwrap();
    let arrival = Arrival {
        uuid: Uuid::from_u128(4),
        name: "dead",
        position: DVec3::new(8.5, 64.0, 8.5),
        view_distance: 2,
    };
    let dead = host_app::admit_with_file(&mut server.app, server.dim, &arrival, &file);
    let raw = server.ticks_all(5);
    let id = player_network_id(server.session_of(dead).unwrap());
    let mut viewer = Viewer::new();
    viewer.receive(sent_to(watcher, raw));
    let last = viewer.seen.into_iter().rev().find(|seen| match seen {
        Seen::Add { id: subject, .. } => *subject == id,
        Seen::Remove { ids } => ids.contains(&id),
        _ => false,
    });
    assert!(
        !matches!(last, Some(Seen::Add { .. })),
        "a player that joins past its death animation stays hidden from a viewer: {last:?}"
    );
}

fn assert_removed_after_death_and_shown_again(
    server: &mut PlayServer,
    target: Entity,
    watcher_session: PlayerSession,
) {
    let target_session = server.session_of(target).unwrap();
    let id = player_network_id(target_session);
    let (raw, target_player) =
        server.ticks_all_to(25, move |world| player_of(world, target_session));
    let removed = |packets: Vec<PacketPayload>| {
        let mut viewer = Viewer::new();
        viewer.receive(packets);
        viewer
            .seen
            .into_iter()
            .filter(|seen| match seen {
                Seen::Event {
                    id: subject,
                    event: 60,
                } => *subject == id,
                Seen::Remove { ids } => ids.contains(&id),
                _ => false,
            })
            .collect::<Vec<Seen>>()
    };
    assert_eq!(
        removed(sent_to(watcher_session, raw.clone())),
        vec![
            Seen::Event { id, event: 60 },
            Seen::Remove { ids: vec![id] }
        ],
        "the viewer gets the smoke, then the removal of the dead player"
    );
    assert_eq!(
        removed(sent_to(target_session, raw)),
        Vec::new(),
        "the dead player is not removed from its own view"
    );
    assert!(
        server.session_of(target).is_some() && target_player.is_some(),
        "the dead player keeps its connection and its entity"
    );
    let target_player = target_player.expect("the dead player keeps its entity");

    let (late, mut joined) = server.join(Uuid::from_u128(3), "late");
    let late_session = server.session_of(late).unwrap();
    let added = |packets: Vec<PacketPayload>| {
        let mut viewer = Viewer::new();
        viewer.receive(packets);
        viewer
            .seen
            .into_iter()
            .filter(|seen| matches!(seen, Seen::Add { id: subject, .. } if *subject == id))
            .count()
    };
    joined.extend(sent_to(late_session, server.ticks_all(5)));
    assert_eq!(
        added(joined),
        0,
        "a viewer that comes into range gets no spawn of the removed player"
    );

    server.at_tick_start(move |world| host_app::set_health(world, target_player, 20.0));
    let raw = server.ticks_all(2);
    assert_eq!(
        [
            added(sent_to(watcher_session, raw.clone())),
            added(sent_to(late_session, raw))
        ],
        [1, 1],
        "each viewer in range gets the spawn of the shown player again"
    );
}

#[derive(Debug, PartialEq)]
enum Respawned {
    Respawn { data_to_keep: KeptPlayerData },
    Position { at: DVec3 },
    Health { health: f32 },
}

fn respawned(packets: &[PacketPayload]) -> Vec<Respawned> {
    packets
        .iter()
        .filter_map(|payload| match payload {
            PacketPayload::Respawn(packet) => Some(Respawned::Respawn {
                data_to_keep: packet.data_to_keep,
            }),
            PacketPayload::PlayerPosition(packet) => Some(Respawned::Position {
                at: packet.position,
            }),
            PacketPayload::SetHealth(packet) => Some(Respawned::Health {
                health: packet.health,
            }),
            _ => None,
        })
        .collect()
}

fn a_respawn_request_restores_a_dead_player_and_shows_it_again() {
    let mut app = host_app::make_host_app();
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins((VanillaEntityPhysicsPlugin, VanillaEntityAttributesPlugin));
    let mut server = PlayServer::start(app, &[(OPERATOR, 2)], 0);
    queue_stone_column(&server, 0, 0);
    let (target, _) = server.join(OPERATOR, "op");
    let (watcher, _) = server.join(WATCHER, "watcher");
    let _ = server.ticks_all(5);
    let target_session = server.session_of(target).unwrap();
    let watcher_session = server.session_of(watcher).unwrap();
    let id = player_network_id(target_session);
    server.queue(
        target,
        &ServerboundChatCommand {
            command: Bounded("kill @s"),
        },
    );
    let (_, (player, dimension, position)) = server.ticks_all_to(2, move |world| {
        let player = player_of(world, target_session).expect("the player is in the dimension");
        let dimension = world.resource::<DimensionLabel>().0;
        let position = world.get::<Transform>(player).unwrap().translation;
        (player, dimension, position)
    });
    let at = position + DVec3::new(3.0, 0.0, 0.0);
    let request = RespawnRequest {
        player,
        dimension,
        transform: Transform::from_translation(at),
    };
    let about_target = |packets: Vec<PacketPayload>| {
        let mut viewer = Viewer::new();
        viewer.receive(packets);
        viewer
            .seen
            .into_iter()
            .filter_map(|seen| match seen {
                Seen::Add { id: subject, .. } if subject == id => Some("spawn"),
                Seen::Remove { ids } if ids.contains(&id) => Some("removal"),
                _ => None,
            })
            .collect::<Vec<_>>()
    };

    server.at_tick_start(move |world| {
        world.write_message(request);
    });
    let (raw, health) = server.ticks_all_to(3, move |world| host_app::health_view(world, player));
    assert_eq!(
        respawned(&sent_to(target_session, raw.clone())),
        vec![
            Respawned::Respawn {
                data_to_keep: KeptPlayerData::new()
            },
            Respawned::Position { at },
            Respawned::Health { health: 20.0 }
        ],
        "PLD-NET-001: respawn, then the position, then the restored health"
    );
    assert_eq!(
        health.unwrap(),
        host_app::HealthView::alive(20.0),
        "PLD-RST-002: the respawned player is alive with its max health"
    );
    assert_eq!(
        about_target(sent_to(watcher_session, raw)),
        vec!["removal", "spawn"],
        "PLD-NET-005: the viewer removes the dead player, then spawns it with the same id"
    );

    server.at_tick_start(move |world| {
        world.write_message(request);
    });
    let raw = server.ticks_all(3);
    assert_eq!(
        respawned(&sent_to(target_session, raw.clone())),
        Vec::new(),
        "PLD-RSP-001: a living player does not respawn"
    );
    assert_eq!(
        about_target(sent_to(watcher_session, raw)),
        Vec::<&str>::new()
    );
}

fn kill_of_players_and_mobs_counts_each_victim() {
    let mut server = start();
    queue_stone_column(&server, 0, 0);
    let (operator, _) = server.join(OPERATOR, "op");
    let mut viewer = Viewer::new();
    viewer.receive(server.ticks(operator, 2));
    for x in [2, 6] {
        let (key, _) = run(
            &mut server,
            operator,
            &mut viewer,
            &format!("summon minecraft:pig {x} 64 4"),
        );
        assert_eq!(key, "commands.summon.success");
    }
    viewer.receive(server.ticks(operator, 1));

    assert_eq!(
        run(&mut server, operator, &mut viewer, "kill @e"),
        (
            "commands.kill.success.multiple".to_owned(),
            vec!["Int(3)".to_owned()]
        )
    );
}

fn two_summons_with_one_uuid_in_one_tick_make_one_mob() {
    let mut server = start();
    queue_stone_column(&server, 0, 0);
    let (operator, _) = server.join(OPERATOR, "op");
    for x in [2, 6] {
        let line = format!("summon minecraft:pig {x} 64 4 {{UUID:[I;1,2,3,4]}}");
        server.queue(
            operator,
            &ServerboundChatCommand {
                command: Bounded(&line),
            },
        );
    }
    let (packets, mobs) = server.ticks_to(operator, 3, |world| mobs_in(world).len());
    let keys: Vec<String> = chats(&packets)
        .iter()
        .map(|reply| translated(reply).0)
        .collect();
    assert_eq!(
        keys,
        ["commands.summon.success", "commands.summon.failed.uuid"],
        "the second summon answers the refusal"
    );
    assert_eq!(mobs, 1, "the second pig with the UUID does not spawn");
}
