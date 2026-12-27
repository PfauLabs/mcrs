use bevy_app::FixedUpdate;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::Add;
use bevy_ecs::message::Messages;
use bevy_ecs::observer::On;
use bevy_ecs::schedule::LogLevel;
use bevy_ecs::schedule::ScheduleBuildSettings;
use bevy_ecs::system::Commands;
use glam::DVec3;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_damage::DamageSource;
use mcrs_minecraft_damage::Hit;
use mcrs_minecraft_damage::HitOutcome;
use mcrs_minecraft_engine_damage::Damaged;
use mcrs_minecraft_engine_damage::Health;
use mcrs_minecraft_engine_damage::type_max_health;
use mcrs_minecraft_engine_entity_motion::BodyStart;
use mcrs_minecraft_engine_entity_motion::mob_body;
use mcrs_minecraft_engine_entity_motion::spawn_server_body;
use mcrs_minecraft_engine_entity_motion_replication::Appearance;
use mcrs_minecraft_engine_entity_motion_replication::EntityMotionReplicationPlugin;
use mcrs_minecraft_engine_entity_motion_replication::NetworkIds;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_mob::MobSwung;
use mcrs_minecraft_engine_mob_ai::MobAiState;
use mcrs_minecraft_engine_mob_attributes::AttributeEdit;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_physics_fixtures::FLOOR;
use mcrs_minecraft_engine_physics_fixtures::StillAi;
use mcrs_minecraft_engine_physics_fixtures::TestScene;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_entity_attribute::InstanceEdit;
use mcrs_minecraft_entity_attribute::InstanceModifier;
use mcrs_minecraft_entity_attribute::ModifierKind;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::kind;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_motion_state::Age;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_field::SwingAnimationKind;
use mcrs_minecraft_protocol_field::entity::MobLooks;
use mcrs_minecraft_replication::MobReport;
use mcrs_minecraft_replication::MobSignal;
use mcrs_minecraft_replication::ReplicationData;
use mcrs_minecraft_replication::SpawnLook;

const PIG: u128 = 0x006d_6273_0000_0000_0000_0000_0000_0002;
const FIRST_ID: EntityId = EntityId(2);

#[derive(Clone, Debug, PartialEq)]
enum Seen {
    Spawn {
        id: EntityId,
        position: DVec3,
        velocity: DVec3,
        health: f32,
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
    let start = BodyStart::at(position);
    let pig = scene.spawn_mob(EntityType::Pig, PIG, start, Mob::default());
    let seen = tick(scene);
    assert!(
        matches!(seen.first(), Some(Seen::Spawn { .. })),
        "the summon spawns in its tick: {seen:?}"
    );
    pig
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
                },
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
    let start = BodyStart::at(start);
    let pig = scene.spawn_mob(EntityType::Pig, PIG, start, Mob::default());
    let first = tick(&mut scene);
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
    let body = BodyState {
        position: DVec3::new(4.5, f64::from(FLOOR), 4.5),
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
fn a_mob_that_a_plugin_spawns_with_a_bundle_is_complete_in_its_tick() {
    let start = BodyStart::at(DVec3::new(4.5, f64::from(FLOOR), 4.5));
    let uuid = EntityUuid::from_u128(PIG);
    let cases: [(&str, fn(&mut Commands, EntityUuid, BodyStart) -> Entity); 2] = [
        ("the kind first", |commands, uuid, start| {
            let mob = (kind::Pig, Mob::default(), mob_body(uuid, start));
            commands.spawn(mob).id()
        }),
        ("the kind last", |commands, uuid, start| {
            let mob = (mob_body(uuid, start), Mob::default(), kind::Pig);
            commands.spawn(mob).id()
        }),
    ];
    for (name, spawn) in cases {
        let mut scene = scene();
        scene.add_still_ai();
        let world = scene.app.world_mut();
        let pig = spawn(&mut world.commands(), uuid, start);
        world.flush();
        let seen = tick(&mut scene);
        let pig = scene.app.world().entity(pig);
        assert!(
            pig.contains::<Attributes>() && pig.contains::<MobAiState<StillAi>>(),
            "{name}"
        );
        let health = type_max_health(EntityType::Pig);
        assert_eq!(
            pig.get::<Health>().map(|health| health.state().health),
            Some(health),
            "{name}"
        );
        assert_eq!(
            seen.first(),
            Some(&Seen::Spawn {
                id: FIRST_ID,
                position: start.body.position,
                velocity: scene.body(pig.id()).expect("the pig has a body").velocity,
                health,
            }),
            "{name}: {seen:?}"
        );
    }
}

#[test]
fn a_mob_that_an_observer_despawns_reaches_no_viewer_and_takes_no_id() {
    let refusals: [(&str, fn(&mut TestScene)); 2] = [
        ("the mob", |scene| {
            scene
                .app
                .add_observer(|add: On<Add<Mob>>, mut commands: Commands| {
                    commands.entity(add.event().entity).despawn();
                });
        }),
        ("the kind", |scene| {
            scene
                .app
                .add_observer(|add: On<Add<kind::Pig>>, mut commands: Commands| {
                    commands.entity(add.event().entity).despawn();
                });
        }),
    ];
    for (name, refuse) in refusals {
        let mut scene = scene();
        scene.add_still_ai();
        refuse(&mut scene);
        let start = BodyStart::at(DVec3::new(4.5, f64::from(FLOOR), 4.5));
        let world = scene.app.world_mut();
        world.spawn((
            kind::Pig,
            Mob::default(),
            mob_body(EntityUuid::from_u128(PIG), start),
        ));
        assert_eq!(ticks(&mut scene, 3), [], "{name}");
        let item = drop_item(&mut scene);
        let world = scene.app.world();
        let first = i32::try_from(FIRST_ID.0).expect("the first id fits");
        assert_eq!(
            world.resource::<NetworkIds>().get(first),
            Some(item),
            "{name}: the id stays free"
        );
    }
}
