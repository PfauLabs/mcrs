use bevy_app::{App, FixedUpdate};
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::message::Messages;
use bevy_ecs::observer::On;
use bevy_ecs::schedule::LogLevel;
use bevy_ecs::schedule::ScheduleBuildSettings;
use bevy_ecs::system::Commands;
use bevy_ecs::world::EntityWorldMut;
use glam::DVec3;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_damage::HitOutcome;
use mcrs_minecraft_engine_damage::Damaged;
use mcrs_minecraft_engine_dimension::{CellEntityIds, EntityIdRange};
use mcrs_minecraft_engine_entity_data::{CustomName, Glowing, Invisible, NameVisible, Small};
use mcrs_minecraft_engine_entity_motion::BodyStart;
use mcrs_minecraft_engine_entity_motion::spawn_server_body;
use mcrs_minecraft_engine_entity_motion_replication::Appearance;
use mcrs_minecraft_engine_entity_motion_replication::EntityMotionReplicationPlugin;
use mcrs_minecraft_engine_entity_motion_replication::NetworkIds;
use mcrs_minecraft_engine_entity_motion_replication::PublishedTile;
use mcrs_minecraft_engine_entity_motion_state::{BodyRequest, BodyWrite};
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob::MobExtras;
use mcrs_minecraft_engine_mob::MobIndex;
use mcrs_minecraft_engine_mob::MobSpawnRequest;
use mcrs_minecraft_engine_mob::MobSwung;
use mcrs_minecraft_engine_mob::SpawnSetup;
use mcrs_minecraft_engine_mob_attributes::AttributeEdit;
use mcrs_minecraft_engine_physics_fixtures::FLOOR;
use mcrs_minecraft_engine_physics_fixtures::TestScene;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_entity_attribute::InstanceEdit;
use mcrs_minecraft_entity_attribute::InstanceModifier;
use mcrs_minecraft_entity_attribute::ModifierKind;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_field::SwingAnimationKind;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, MobLooks};
use mcrs_minecraft_replication::EntryState;
use mcrs_minecraft_replication::MobReport;
use mcrs_minecraft_replication::MobSignal;
use mcrs_minecraft_replication::ReplicationData;
use mcrs_minecraft_replication::ReportedEntry;
use mcrs_minecraft_replication::SpawnLook;
use mcrs_minecraft_text::IntoText;

use crate::still::entry;

const PIG: u128 = 0x006d_6273_0000_0000_0000_0000_0000_0002;
const FIRST_ID: EntityId = EntityId(2);
const HIGH: DVec3 = DVec3::new(4.5, FLOOR as f64 + 6.0, 4.5);

#[derive(Clone, Debug, PartialEq)]
enum Seen {
    Spawn {
        id: EntityId,
        position: DVec3,
        velocity: DVec3,
        health: f32,
        entries: Vec<ReportedEntry>,
    },
    Entries {
        id: EntityId,
        entries: Vec<ReportedEntry>,
    },
    Move {
        id: EntityId,
        position: DVec3,
        on_ground: bool,
        health: f32,
        dying: bool,
    },
    Signal {
        id: EntityId,
        signal: MobSignal,
    },
    Attribute {
        id: EntityId,
        attribute: Attribute,
        modifiers: usize,
    },
    Despawn {
        id: EntityId,
    },
    Other,
}

fn scene() -> TestScene {
    let mut scene = TestScene::new(1, 0, 0, 0);
    scene
        .app
        .world_mut()
        .resource_mut::<CellEntityIds>()
        .add(EntityIdRange::starting_at(FIRST_ID.0).expect("a small range"));
    scene.app.add_plugins(EntityMotionReplicationPlugin);
    scene.app.edit_schedule(FixedUpdate, |schedule| {
        schedule.set_build_settings(ScheduleBuildSettings {
            ambiguity_detection: LogLevel::Error,
            ..ScheduleBuildSettings::default()
        });
    });
    scene
}

fn summon(scene: &mut TestScene, position: DVec3) -> Entity {
    summon_with(scene, position, MobExtras::default()).0
}

fn summon_with(scene: &mut TestScene, position: DVec3, extras: MobExtras) -> (Entity, Vec<Seen>) {
    scene.app.world_mut().write_message(MobSpawnRequest {
        entity_type: EntityType::Pig,
        position,
        uuid: PIG,
        setup: SpawnSetup::None,
        extras,
    });
    let seen = tick(scene);
    assert!(
        matches!(seen.first(), Some(Seen::Spawn { .. })),
        "the summon spawns in its tick: {seen:?}"
    );
    let pig = scene
        .app
        .world()
        .resource::<MobIndex>()
        .get(EntityUuid::from_u128(PIG))
        .expect("the pig is indexed");
    (pig, seen)
}

fn tick(scene: &mut TestScene) -> Vec<Seen> {
    scene.step();
    let deltas = scene.app.world_mut().resource_mut::<TileEvents>().take();
    deltas
        .tiles
        .into_iter()
        .flat_map(|delta| delta.events)
        .map(|event| {
            let id = event.subject;
            match event.event {
                EntityEvent::Spawn(ReplicationData::Mob(MobReport::Spawn(spawn))) => Seen::Spawn {
                    id,
                    position: spawn.state.position,
                    velocity: spawn.state.velocity,
                    health: spawn.state.health,
                    entries: spawn.entries,
                },
                EntityEvent::Data(ReplicationData::Mob(MobReport::Entries(entries))) => {
                    Seen::Entries { id, entries }
                }
                EntityEvent::Move(ReplicationData::Mob(MobReport::Move(state))) => Seen::Move {
                    id,
                    position: state.position,
                    on_ground: state.on_ground,
                    health: state.health,
                    dying: state.dying,
                },
                EntityEvent::Data(ReplicationData::Mob(MobReport::Signal(signal))) => {
                    Seen::Signal { id, signal }
                }
                EntityEvent::Data(ReplicationData::Mob(MobReport::Attribute(attribute))) => {
                    Seen::Attribute {
                        id,
                        attribute: attribute.attribute,
                        modifiers: attribute
                            .instance
                            .map_or(0, |instance| instance.modifiers().len()),
                    }
                }
                EntityEvent::Despawn => Seen::Despawn { id },
                _ => Seen::Other,
            }
        })
        .collect()
}

fn ticks(scene: &mut TestScene, count: usize) -> Vec<Seen> {
    (0..count).flat_map(|_| tick(scene)).collect()
}

fn hurt(scene: &mut TestScene, pig: Entity, amount: f32) {
    scene
        .hit(pig, Hit::new(amount, DamageSource::of(7)))
        .expect("the pig has a key and a body");
}

fn outcome(scene: &TestScene, pig: Entity) -> Option<HitOutcome> {
    (scene.app.world().resource::<Messages<Damaged>>())
        .iter_current_update_messages()
        .filter(|damaged| damaged.target == pig)
        .map(|damaged| damaged.report.outcome)
        .last()
}

fn swing(scene: &mut TestScene, pig: Entity, hand: Hand, animation: SwingAnimationKind) {
    scene.app.world_mut().write_message(MobSwung {
        entity: pig,
        hand,
        animation,
        duration: 6,
    });
}

#[test]
fn a_pig_that_starts_to_fall_in_the_tick_of_its_spawn_is_announced_with_the_state_of_that_tick() {
    let mut scene = scene();
    let start = DVec3::new(4.5, f64::from(FLOOR) + 6.0, 4.5);
    scene.app.world_mut().write_message(MobSpawnRequest {
        entity_type: EntityType::Pig,
        position: start,
        uuid: PIG,
        setup: SpawnSetup::None,
        extras: MobExtras::default(),
    });
    let first = tick(&mut scene);
    let pig = (scene.app.world().resource::<MobIndex>())
        .get(EntityUuid::from_u128(PIG))
        .expect("the pig is indexed");
    let body = scene.body(pig).expect("the pig has a body");
    assert!(
        body.velocity.y < 0.0,
        "the pig starts to fall in its spawn tick"
    );
    assert_eq!(
        first.first(),
        Some(&Seen::Spawn {
            id: FIRST_ID,
            position: body.position,
            velocity: body.velocity,
            health: 10.0,
            entries: Vec::new(),
        }),
        "{first:#?}"
    );
    let seen = ticks(&mut scene, 60);
    let floor = DVec3::new(4.5, f64::from(FLOOR), 4.5);
    assert!(
        seen.iter().any(|seen| matches!(
            seen,
            Seen::Move { position, on_ground: true, .. } if *position == floor
        )),
        "the landing reports the floor with the ground flag: {seen:#?}"
    );
    assert_eq!(ticks(&mut scene, 5), [], "a pig at rest publishes nothing");
}

#[test]
fn a_changed_syncable_instance_of_a_mob_is_published_once() {
    let mut scene = scene();
    let pig = summon(&mut scene, DVec3::new(4.5, f64::from(FLOOR), 4.5));
    ticks(&mut scene, 5);
    let slow = |attribute| {
        AttributeEdit::instance(
            pig,
            attribute,
            InstanceEdit::Put(InstanceModifier::new(
                "test:slow".parse().expect("a key"),
                -0.5,
                ModifierOperation::AddMultipliedTotal,
                ModifierKind::Permanent,
            )),
        )
    };
    let attributes = |seen: Vec<Seen>| -> Vec<Seen> {
        seen.into_iter()
            .filter(|seen| matches!(seen, Seen::Attribute { .. }))
            .collect()
    };

    scene
        .app
        .world_mut()
        .trigger(slow(Attribute::MovementSpeed));
    assert_eq!(
        attributes(ticks(&mut scene, 3)),
        [Seen::Attribute {
            id: FIRST_ID,
            attribute: Attribute::MovementSpeed,
            modifiers: 1,
        }],
        "the next update holds the entry"
    );
    assert_eq!(attributes(ticks(&mut scene, 10)), [], "the entry goes once");

    scene.app.world_mut().trigger(slow(Attribute::FollowRange));
    assert_eq!(
        attributes(ticks(&mut scene, 10)),
        [],
        "follow_range is not syncable"
    );
}

#[test]
fn a_killed_mob_is_hurt_dies_and_is_removed_after_its_death_time() {
    let mut scene = scene();
    let pig = summon(&mut scene, DVec3::new(4.5, f64::from(FLOOR), 4.5));
    ticks(&mut scene, 5);

    hurt(&mut scene, pig, 1.0);
    let hurt_tick = tick(&mut scene);
    assert_eq!(outcome(&scene, pig), Some(HitOutcome::Full));
    assert_eq!(
        hurt_tick.get(..2),
        Some(
            &[
                Seen::Signal {
                    id: FIRST_ID,
                    signal: MobSignal::Hurt { damage_type: 7 },
                },
                Seen::Move {
                    id: FIRST_ID,
                    position: DVec3::new(4.5, f64::from(FLOOR), 4.5),
                    on_ground: true,
                    health: 9.0,
                    dying: false,
                },
            ][..]
        ),
        "the hit precedes the state that holds it: {hurt_tick:#?}"
    );
    ticks(&mut scene, 25);

    hurt(&mut scene, pig, f32::MAX);
    let death = tick(&mut scene);
    let died = death.iter().position(|seen| {
        *seen
            == Seen::Signal {
                id: FIRST_ID,
                signal: MobSignal::Died,
            }
    });
    let dying = death
        .iter()
        .position(|seen| matches!(seen, Seen::Move { health, dying: true, .. } if *health == 0.0));
    assert!(
        died.is_some() && died < dying,
        "the death event, then the dying state: {death:#?}"
    );

    let rest = ticks(&mut scene, 25);
    let gone: Vec<&Seen> = rest
        .iter()
        .filter(|seen| matches!(seen, Seen::Signal { .. } | Seen::Despawn { .. }))
        .collect();
    assert_eq!(
        gone,
        [
            &Seen::Signal {
                id: FIRST_ID,
                signal: MobSignal::Removed,
            },
            &Seen::Despawn { id: FIRST_ID },
        ],
        "the smoke, then the removal, once"
    );
    assert!(
        scene.app.world().get_entity(pig).is_err(),
        "the pig left the world"
    );
}

#[test]
fn an_accepted_mob_swing_publishes_one_swing_signal_and_no_move() {
    let mut scene = scene();
    let pig = summon(&mut scene, DVec3::new(4.5, f64::from(FLOOR), 4.5));
    ticks(&mut scene, 5);

    swing(&mut scene, pig, Hand::Off, SwingAnimationKind::Stab);
    assert_eq!(
        tick(&mut scene),
        [Seen::Signal {
            id: FIRST_ID,
            signal: MobSignal::Swing {
                hand: Hand::Off,
                animation: SwingAnimationKind::Stab,
                duration: 6,
            },
        }],
        "a stationary mob swing publishes only the signal without an extraneous move"
    );
    assert_eq!(
        tick(&mut scene),
        [],
        "a stationary mob swing is cleared after publishing and does not repeat"
    );
    swing(&mut scene, pig, Hand::Main, SwingAnimationKind::Whack);
    assert_eq!(tick(&mut scene), [], "the cooldown refuses the next swing");
}

fn summon_pig(scene: &mut TestScene) -> Entity {
    summon(scene, DVec3::new(4.5, f64::from(FLOOR), 4.5))
}

fn drop_item(scene: &mut TestScene) -> Entity {
    drop_item_at(scene, DVec3::new(4.5, f64::from(FLOOR), 4.5))
}

fn drop_item_at(scene: &mut TestScene, position: DVec3) -> Entity {
    let body = BodyState {
        position,
        ..BodyState::default()
    };
    let world = scene.app.world_mut();
    let item = world
        .spawn((
            Age::new(0),
            Appearance {
                look: SpawnLook::Mob(MobLooks::default()),
            },
        ))
        .id();
    spawn_server_body(
        world.commands().entity(item),
        EntityUuid::from_u128(7),
        EntityType::Item,
        BodyStart::new(body),
    );
    world.flush();
    tick(scene);
    item
}

fn join_player(scene: &mut TestScene) -> Entity {
    scene.app.world_mut().spawn(Owner(PlayerSession(3))).id()
}

#[test]
fn a_network_id_names_its_entity_until_the_entity_despawns() {
    let cases: [(&str, fn(&mut TestScene) -> Entity, i32); 3] = [
        ("mob", summon_pig, 2),
        ("item", drop_item, 2),
        ("player", join_player, 7),
    ];
    for (name, spawn, id) in cases {
        let mut scene = scene();
        let entity = spawn(&mut scene);
        let world = scene.app.world_mut();
        assert_eq!(
            world.resource::<NetworkIds>().get(id),
            Some(entity),
            "{name}"
        );
        world.despawn(entity);
        assert_eq!(world.resource::<NetworkIds>().get(id), None, "{name}");
    }
}

#[test]
fn trk_spn_001_the_spawn_of_a_mob_carries_the_entries_of_its_components_and_marks_a_default() {
    let mut scene = scene();
    scene
        .app
        .add_observer(|mob: On<Add<Mob>>, mut commands: Commands| {
            commands.entity(mob.entity).insert((
                NameVisible(false),
                Glowing(true),
                Invisible(false),
            ));
        });
    let extras = MobExtras {
        custom_name: Some("Bob".into()),
        ..MobExtras::default()
    };

    let (_, seen) = summon_with(&mut scene, HIGH, extras);

    let Some(Seen::Spawn { entries, .. }) = seen.first() else {
        panic!("a spawn: {seen:?}");
    };
    assert_eq!(
        *entries,
        [
            entry(0, MetaDataValue::Byte(0x40)),
            entry(2, MetaDataValue::OptionalText(Some("Bob".into_text()))),
            ReportedEntry {
                state: EntryState::Default,
                ..entry(3, MetaDataValue::Boolean(false))
            },
        ]
    );
    assert_eq!(
        entries_of(ticks(&mut scene, 5)),
        [] as [Vec<ReportedEntry>; 0],
        "the values of the spawn go once"
    );
}

#[test]
fn trk_data_005_a_changed_entry_of_a_moving_entity_is_published_once() {
    let cases: [(&str, fn(&mut TestScene) -> Entity); 2] = [
        ("mob", |scene| summon(scene, HIGH)),
        ("item", |scene| drop_item_at(scene, HIGH)),
    ];
    for (name, spawn) in cases {
        let mut scene = scene();
        let entity = spawn(&mut scene);
        let mut after = |change: fn(EntityWorldMut)| {
            change(scene.app.world_mut().entity_mut(entity));
            let seen = tick(&mut scene);
            assert!(
                seen.iter().any(|seen| matches!(seen, Seen::Move { .. })),
                "{name} falls: {seen:?}"
            );
            assert_eq!(
                entries_of(tick(&mut scene)),
                [] as [Vec<ReportedEntry>; 0],
                "{name}: a change goes once"
            );
            entries_of(seen)
        };
        assert_eq!(
            after(|mut entity| {
                entity.insert((CustomName(Some("Bob".into_text())), Glowing(true)));
            }),
            [[
                entry(0, MetaDataValue::Byte(0x40)),
                entry(2, MetaDataValue::OptionalText(Some("Bob".into_text()))),
            ]],
            "{name}"
        );
        assert_eq!(
            after(|mut entity| {
                entity.remove::<Glowing>();
            }),
            [[removed(entry(0, MetaDataValue::Byte(0)))]],
            "{name}: a removal reports the default"
        );
        assert_eq!(
            after(|mut entity| {
                entity.insert(Small(true));
            }),
            [] as [Vec<ReportedEntry>; 0],
            "{name}: an armor stand has this entry, not this kind"
        );

        let tile = |scene: &TestScene| {
            let world = scene.app.world();
            world.get::<PublishedTile>(entity).copied()
        };
        let before = tile(&scene);
        let world = scene.app.world_mut();
        world.entity_mut(entity).insert(Glowing(true));
        world.write_message(BodyRequest::new(
            entity,
            BodyWrite::Position(HIGH + DVec3::X * 40.0),
        ));
        assert_eq!(
            entries_of(ticks(&mut scene, 2)),
            [[entry(0, MetaDataValue::Byte(0x40))]],
            "{name}: a change in the tick of a tile crossing goes once"
        );
        assert_ne!(tile(&scene), before, "{name}: the tile changed");

        let world = scene.app.world_mut();
        world.entity_mut(entity).insert(Glowing(false));
        world.despawn(entity);
        let seen = tick(&mut scene);
        assert!(
            matches!(seen.last(), Some(Seen::Despawn { .. })),
            "{name}: {seen:?}"
        );
        assert_eq!(
            entries_of(seen),
            [] as [Vec<ReportedEntry>; 0],
            "{name}: a change in the tick of a despawn does not go out"
        );
    }
}

fn glow_plugin(app: &mut App) {
    app.add_observer(|mob: On<Add<Mob>>, mut commands: Commands| {
        commands.entity(mob.entity).insert(Glowing(true));
    });
}

fn hide_plugin(app: &mut App) {
    app.add_observer(|mob: On<Add<Mob>>, mut commands: Commands| {
        commands.entity(mob.entity).insert(Invisible(true));
    });
}

#[test]
fn trk_data_005_two_plugins_own_one_bit_each_of_the_flags_of_a_mob() {
    let mut scene = scene();
    scene.app.add_plugins((glow_plugin, hide_plugin));
    let flags = |bits| entry(0, MetaDataValue::Byte(bits));

    let (mob, seen) = summon_with(&mut scene, HIGH, MobExtras::default());
    let Some(Seen::Spawn { entries, .. }) = seen.first() else {
        panic!("a spawn: {seen:?}");
    };
    assert_eq!(*entries, [flags(0x60)], "both bits");

    scene.app.world_mut().entity_mut(mob).remove::<Glowing>();
    assert_eq!(
        entries_of(tick(&mut scene)),
        [[flags(0x20)]],
        "the bit of the other plugin stays"
    );
    scene.app.world_mut().entity_mut(mob).remove::<Invisible>();
    assert_eq!(entries_of(tick(&mut scene)), [[removed(flags(0))]]);
}

fn removed(entry: ReportedEntry) -> ReportedEntry {
    ReportedEntry {
        state: EntryState::Removed,
        ..entry
    }
}

fn entries_of(seen: Vec<Seen>) -> Vec<Vec<ReportedEntry>> {
    seen.into_iter()
        .filter_map(|seen| match seen {
            Seen::Entries { entries, .. } => Some(entries),
            _ => None,
        })
        .collect()
}
