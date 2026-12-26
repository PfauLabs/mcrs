use std::collections::BTreeSet;

use bevy_app::FixedUpdate;
use bevy_ecs::component::ComponentId;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::ResMut;
use bytes::Bytes;
use mcrs_minecraft_debug_value::DebugChange;
use mcrs_minecraft_debug_value::DebugType;
use mcrs_minecraft_debug_value::DebugUpdate;
use mcrs_minecraft_debug_value::DebugValue;
use mcrs_minecraft_engine_debug::DebugSet;
use mcrs_minecraft_engine_debug::SetDebugValue;
use mcrs_minecraft_engine_dimension::DimensionPlugins;
use mcrs_minecraft_engine_mob_ai::MobAiPlugin;
use mcrs_minecraft_engine_mob_debug::MobDebugPlugin;
use mcrs_minecraft_engine_mob_navigation::SearchTraces;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_physics_fixtures::Errands;
use mcrs_minecraft_engine_shared::PlayerOpLevel;
use mcrs_minecraft_entity_data_key::damage_type_tag_keys::PANIC_CAUSES;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundDebugSubscriptionRequest;
use mcrs_minecraft_vanilla_mob_ai::FarmAnimal;
use mcrs_minecraft_vanilla_mob_ai::FarmAnimalGoals;
use mcrs_minecraft_wire::Bounded;
use mcrs_minecraft_wire::Encode;

const TYPES: [DebugType; 2] = [DebugType::GoalSelectors, DebugType::EntityPaths];

#[derive(Resource, Default)]
struct Written(Vec<SetDebugValue>);

fn collect(mut values: MessageReader<SetDebugValue>, mut written: ResMut<Written>) {
    written.0.extend(values.read().cloned());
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

fn written(errands: &mut Errands) -> Vec<SetDebugValue> {
    let mut written = errands.scene.app.world_mut().resource_mut::<Written>();
    std::mem::take(&mut written.0)
}

#[test]
fn a_mob_has_debug_values_and_traced_searches_only_while_an_operator_listens() {
    let mut errands = Errands::new(1);
    let app = &mut errands.scene.app;
    app.add_plugins((
        MobDebugPlugin,
        MobAiPlugin::new(
            |kind| (kind == EntityType::Pig).then(|| FarmAnimalGoals::new(FarmAnimal::Pig)),
            PANIC_CAUSES,
        ),
    ));
    let plugins = app
        .world_mut()
        .remove_resource::<DimensionPlugins>()
        .expect("the debug plugins are dimension plugins");
    plugins.build(
        &"minecraft:overworld".parse().expect("a key"),
        app.main_mut(),
    );
    app.init_resource::<Written>().add_systems(
        FixedUpdate,
        collect.after(DebugSet::Write).before(DebugSet::Publish),
    );
    let player = errands.player([3, 0, 0]);
    let pig = errands.pig(1, [0, 0, 0]);
    set_level(&mut errands, player, 0);
    errands.step();

    subscribe(&mut errands, player, &TYPES);
    walk(&mut errands, pig, [8, 0, 8]);
    assert!(!traced(&errands), "no operator");
    assert_eq!(written(&mut errands), [], "no operator");
    let unheard = components(&errands, pig);

    set_level(&mut errands, player, PlayerOpLevel::GAMEMASTERS);
    errands.step();
    walk(&mut errands, pig, [-8, 0, 8]);
    assert!(traced(&errands));
    let heard = components(&errands, pig);
    assert!(heard.is_superset(&unheard));
    assert_eq!(heard.difference(&unheard).count(), 2);
    let searched = written(&mut errands).into_iter().any(|value| {
        matches!(
            value.change,
            DebugChange::Update(DebugUpdate::Set(DebugValue::Path(path)))
                if !path.route.closed.is_empty()
        )
    });
    assert!(searched, "a path has the data of its search");

    subscribe(&mut errands, player, &[]);
    errands.steps(2);
    assert!(!traced(&errands));
    assert_eq!(components(&errands, pig), unheard);
    let mut cleared: Vec<_> = written(&mut errands)
        .into_iter()
        .filter_map(|value| match value.change {
            DebugChange::Update(DebugUpdate::Clear(kind)) => Some((value.entity, kind)),
            _ => None,
        })
        .collect();
    cleared.sort_by_key(|&(_, kind)| kind);
    assert_eq!(cleared, TYPES.map(|kind| (pig, kind)));
}
