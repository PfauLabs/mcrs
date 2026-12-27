use std::collections::BTreeSet;

use bevy_ecs::component::ComponentId;
use bevy_ecs::entity::Entity;
use bytes::Bytes;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_engine_tile_delta::SubjectEvent;
use mcrs_minecraft_debug_value::DebugChange;
use mcrs_minecraft_debug_value::DebugPath;
use mcrs_minecraft_debug_value::DebugType;
use mcrs_minecraft_debug_value::DebugTypes;
use mcrs_minecraft_debug_value::DebugUpdate;
use mcrs_minecraft_debug_value::DebugValue;
use mcrs_minecraft_debug_value::PathCountdown;
use mcrs_minecraft_debug_value::PathNode;
use mcrs_minecraft_debug_value::PathRoute;
use mcrs_minecraft_engine_dimension::DimensionPlugins;
use mcrs_minecraft_engine_entity_motion::BodyStart;
use mcrs_minecraft_engine_entity_motion_replication::EntityMotionReplicationPlugin;
use mcrs_minecraft_engine_entity_motion_state::MotionId;
use mcrs_minecraft_engine_mob_ai::MobAiPlugin;
use mcrs_minecraft_engine_mob_debug::MobDebugPlugin;
use mcrs_minecraft_engine_mob_navigation::SearchTraces;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_physics_fixtures::Errands;
use mcrs_minecraft_engine_player::Replicated;
use mcrs_minecraft_engine_player::Visibility;
use mcrs_minecraft_engine_shared::PlayerOpLevel;
use mcrs_minecraft_engine_shared::RowSight;
use mcrs_minecraft_engine_shared::TileEvents;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_key::TileKey;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundDebugSubscriptionRequest;
use mcrs_minecraft_replication::DebugReceiver;
use mcrs_minecraft_replication::MobReport;
use mcrs_minecraft_replication::OperatorStatus;
use mcrs_minecraft_replication::PlayerData;
use mcrs_minecraft_replication::ReplicationData;
use mcrs_minecraft_wire::Bounded;
use mcrs_minecraft_wire::Encode;
use mcrs_minecraft_wire::VarInt;

use crate::pig_mind::pig_mind;

const TYPES: [DebugType; 2] = [DebugType::GoalSelectors, DebugType::EntityPaths];
const PIG: EntityId = EntityId(2);

fn scene() -> Errands {
    let mut errands = Errands::new(1);
    let app = &mut errands.scene.app;
    app.add_plugins((
        EntityMotionReplicationPlugin,
        MobDebugPlugin,
        MobAiPlugin::new(pig_mind, PANIC_CAUSES),
    ));
    let plugins = app
        .world_mut()
        .remove_resource::<DimensionPlugins>()
        .expect("the debug plugins are dimension plugins");
    plugins.build(
        &"minecraft:overworld".parse().expect("a key"),
        app.main_mut(),
    );
    errands
}

fn publish(errands: &mut Errands, entity: Entity) {
    let world = errands.scene.app.world_mut();
    world.entity_mut(entity).remove::<MotionId>();
}

fn subscribe(errands: &mut Errands, player: Entity, types: &[DebugType]) {
    let mut body = Vec::new();
    ServerboundDebugSubscriptionRequest {
        types: Bounded(types.to_vec()),
    }
    .encode(&mut body)
    .expect("a request encodes");
    errands
        .scene
        .app
        .world_mut()
        .trigger(Received::<ServerboundDebugSubscriptionRequest>::new(
            player,
            Bytes::from(body),
        ));
}

fn set_level(errands: &mut Errands, player: Entity, level: u8) {
    errands
        .scene
        .app
        .world_mut()
        .entity_mut(player)
        .insert(PlayerOpLevel(level));
}

fn walk(errands: &mut Errands, pig: Entity, to: [i32; 3]) {
    errands.order(pig, Errands::to(to), 0);
    errands.steps(10);
}

fn components(errands: &Errands, pig: Entity) -> BTreeSet<ComponentId> {
    let entity = errands.scene.app.world().entity(pig);
    entity.archetype().components().iter().copied().collect()
}

fn traced(errands: &Errands) -> bool {
    errands
        .scene
        .app
        .world()
        .get_resource::<SearchTraces>()
        .is_some()
}

fn events(errands: &mut Errands) -> Vec<SubjectEvent<ReplicationData>> {
    let mut events = errands.scene.app.world_mut().resource_mut::<TileEvents>();
    let tiles = events.take().tiles.into_iter();
    tiles.flat_map(|delta| delta.events).collect()
}

fn changes(errands: &mut Errands) -> Vec<DebugChange> {
    events(errands)
        .into_iter()
        .filter_map(|event| match event {
            SubjectEvent {
                subject: PIG,
                event: EntityEvent::Data(ReplicationData::Mob(MobReport::Debug(change))),
            } => Some(change),
            _ => None,
        })
        .collect()
}

#[test]
fn a_mob_has_debug_values_and_traced_searches_only_while_an_operator_listens() {
    let mut errands = scene();
    let player = errands.player([3, 0, 0]);
    let pig = errands.pig(PIG.0, [0, 0, 0]);
    publish(&mut errands, pig);
    set_level(&mut errands, player, 0);
    errands.step();

    subscribe(&mut errands, player, &TYPES);
    walk(&mut errands, pig, [8, 0, 8]);
    assert!(!traced(&errands), "no operator");
    assert_eq!(changes(&mut errands), [], "no operator");
    let unheard = components(&errands, pig);

    set_level(&mut errands, player, PlayerOpLevel::GAMEMASTERS);
    errands.step();
    walk(&mut errands, pig, [-8, 0, 8]);
    assert!(traced(&errands));
    let heard = components(&errands, pig);
    assert!(heard.is_superset(&unheard));
    assert_eq!(heard.difference(&unheard).count(), 3);
    let searched = changes(&mut errands).into_iter().any(|change| {
        matches!(
            change,
            DebugChange::Update(DebugUpdate::Set(DebugValue::Path(path)))
                if !path.route.closed.is_empty()
        )
    });
    assert!(searched, "a path has the data of its search");

    subscribe(&mut errands, player, &[]);
    errands.steps(2);
    assert!(!traced(&errands));
    assert_eq!(components(&errands, pig), unheard);
    let mut cleared = changes(&mut errands);
    cleared.sort_by_key(DebugChange::kind);
    assert_eq!(
        cleared,
        TYPES.map(|kind| DebugChange::Update(DebugUpdate::Clear(kind)))
    );
}

#[test]
fn dbgv_val_003_each_request_of_a_tick_goes_out_in_order() {
    let mut errands = scene();
    let player = errands.player([3, 0, 0]);
    set_level(&mut errands, player, PlayerOpLevel::GAMEMASTERS);
    subscribe(&mut errands, player, &TYPES);
    let receiver = |types: &[DebugType]| DebugReceiver {
        types: types.iter().copied().collect::<DebugTypes>(),
        operator: OperatorStatus::Operator,
    };
    let cases: [(&str, fn(&mut Errands, Entity), Vec<DebugReceiver>); 5] = [
        ("before the player is replicated", |_, _| {}, vec![]),
        (
            "the player is replicated",
            |errands, player| {
                let replicated = Replicated {
                    id: EntityId(9),
                    tile: TileKey::new(0, 0, 0),
                    visibility: Visibility::Shown,
                    sight: RowSight::default(),
                };
                let world = errands.scene.app.world_mut();
                world.entity_mut(player).insert(replicated);
            },
            vec![receiver(&TYPES)],
        ),
        ("no request", |_, _| {}, vec![]),
        (
            "two requests",
            |errands, player| {
                subscribe(errands, player, &[]);
                subscribe(errands, player, &TYPES);
            },
            vec![receiver(&[]), receiver(&TYPES)],
        ),
        (
            "a request, the loss of the operator status and a smaller tile",
            |errands, player| {
                subscribe(errands, player, &TYPES);
                set_level(errands, player, 0);
                let world = errands.scene.app.world_mut();
                let mut replicated = world.get_mut::<Replicated>(player).unwrap();
                replicated.tile = TileKey::new(-1, 0, 0);
            },
            vec![DebugReceiver {
                types: TYPES.into_iter().collect(),
                operator: OperatorStatus::NotOperator,
            }],
        ),
    ];
    for (case, act, expected) in cases {
        act(&mut errands, player);
        errands.step();
        let receivers: Vec<_> = events(&mut errands)
            .into_iter()
            .filter_map(|event| match event.event {
                EntityEvent::Data(ReplicationData::Player(PlayerData::DebugReceiver(receiver))) => {
                    Some(receiver)
                }
                _ => None,
            })
            .collect();
        assert_eq!(receivers, expected, "{case}");
    }
}

#[test]
fn dbgv_plg_001_a_value_of_a_plugin_stays_until_the_plugin_changes_or_removes_it() {
    type Step = fn(&mut Errands, Entity, Entity);
    let set = |countdown| {
        DebugChange::Update(DebugUpdate::Set(DebugValue::Path(DebugPath {
            route: route(),
            countdown: PathCountdown(VarInt(countdown)),
        })))
    };
    let clear = || DebugChange::Update(DebugUpdate::Clear(DebugType::EntityPaths));
    let cases: [(&str, Step, Vec<DebugChange>); 9] = [
        (
            "before the first publication",
            |errands, _, entity| insert(errands, entity, 100),
            vec![],
        ),
        (
            "the first publication",
            |errands, _, entity| publish(errands, entity),
            vec![set(100)],
        ),
        ("no change", |_, _, _| {}, vec![]),
        (
            "only the countdown",
            |errands, _, entity| {
                let world = errands.scene.app.world_mut();
                let countdown = PathCountdown(VarInt(99));
                world.entity_mut(entity).insert(countdown);
            },
            vec![DebugChange::Countdown(PathCountdown(VarInt(99)))],
        ),
        (
            "the plugin removes the component",
            |errands, _, entity| {
                let world = errands.scene.app.world_mut();
                world.entity_mut(entity).remove::<PathRoute>();
            },
            vec![clear()],
        ),
        (
            "a value while nobody listens",
            |errands, player, entity| {
                subscribe(errands, player, &[]);
                insert(errands, entity, 80);
            },
            vec![],
        ),
        (
            "an operator listens",
            |errands, player, _| subscribe(errands, player, &TYPES),
            vec![set(80)],
        ),
        (
            "a path with no node",
            |errands, _, entity| {
                let world = errands.scene.app.world_mut();
                world.entity_mut(entity).insert(PathRoute::default());
            },
            vec![clear()],
        ),
        (
            "the entity is removed",
            |errands, _, entity| {
                errands.scene.app.world_mut().despawn(entity);
            },
            vec![],
        ),
    ];
    let mut errands = scene();
    let player = errands.player([3, 0, 0]);
    set_level(&mut errands, player, PlayerOpLevel::GAMEMASTERS);
    subscribe(&mut errands, player, &TYPES);
    let entity = errands.scene.spawn(
        PIG,
        EntityUuid::from_u128(1),
        BodyStart::at(Errands::block([0, 0, 0]).bottom_centre()),
        EntityType::Cow,
    );
    for (case, act, expected) in cases {
        act(&mut errands, player, entity);
        errands.step();
        assert_eq!(changes(&mut errands), expected, "{case}");
    }
}

fn route() -> PathRoute {
    PathRoute {
        nodes: vec![PathNode::target(Errands::block([4, 0, 0]))],
        ..PathRoute::default()
    }
}

fn insert(errands: &mut Errands, entity: Entity, countdown: i32) {
    let world = errands.scene.app.world_mut();
    let countdown = PathCountdown(VarInt(countdown));
    world.entity_mut(entity).insert((route(), countdown));
}
