use bevy_app::App;
use bevy_app::FixedPostUpdate;
use bevy_ecs::bundle::Bundle;
use glam::DVec3;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
use mcrs_minecraft_engine_dimension::DimensionPlugins;
use mcrs_minecraft_engine_entity::EquipmentCommandsExt;
use mcrs_minecraft_engine_entity_motion::still_body;
use mcrs_minecraft_engine_entity_motion_replication::EquipmentReplicationPlugin;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::kind::ArmorStand;
use mcrs_minecraft_entity_visual::Equipment;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::{Count, ItemTemplate, Kind, PatchEntry, UndecodedWireValue};
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::{test_item_table, test_registries};
use mcrs_minecraft_replication::{MobReport, ReplicationData, WornStacks};

use crate::motion::app;
use crate::still::{taken, tick};

const CUSTOM_DATA: ComponentType = ComponentType(DataComponentType::CustomData.id().number());

fn saddle() -> ItemTemplate {
    ItemTemplate::new(Kind(Item::Saddle.id().number()), Count::ONE)
}

fn wearing(slot: EquipmentSlot) -> Equipment {
    let mut equipment = Equipment::default();
    equipment.set(slot, Some(saddle()));
    equipment
}

fn seen(slots: &[(EquipmentSlot, ItemTemplate)]) -> EntityEvent<ReplicationData> {
    let items = test_item_table();
    let names = RegistryNames::new(test_registries(), &items);
    let stacks = slots
        .iter()
        .map(|(slot, stack)| (*slot, WireStack::write(Some(stack), &names).unwrap()));
    EntityEvent::Data(WornStacks::from_iter(stacks).into())
}

fn worn(slot: EquipmentSlot) -> EntityEvent<ReplicationData> {
    seen(&[(slot, saddle())])
}

fn tagged(bytes: usize) -> ItemTemplate {
    let length = i32::try_from(bytes).unwrap().to_be_bytes();
    let tag = [&[10, 7, 0, 1, b'a'][..], &length, &vec![0; bytes], &[0]].concat();
    let secret = UndecodedWireValue::new(CUSTOM_DATA, tag);
    saddle().with_entry(PatchEntry::Value(secret))
}

fn equipped_app(equipment: EquipmentReplicationPlugin) -> App {
    let mut app = app(|blocks| blocks.stone);
    app.insert_resource(CurrentRegistries::new(test_registries().clone()))
        .insert_resource(test_item_table())
        .add_plugins(equipment);
    let plugins = app
        .world_mut()
        .remove_resource::<DimensionPlugins>()
        .unwrap();
    plugins.build(&OVERWORLD.into(), app.main_mut());
    app
}

fn stand() -> impl Bundle {
    (
        ArmorStand,
        still_body(
            EntityUuid::from_u128(7),
            DVec3::new(0.5, 3.0, 0.5),
            OrientationState::default(),
        ),
    )
}

fn post_tick(app: &mut App) -> Vec<EntityEvent<ReplicationData>> {
    let mut events = tick(app);
    app.world_mut().run_schedule(FixedPostUpdate);
    events.extend(taken(app));
    events
}

#[test]
fn pld_eqp_003_an_entity_reports_its_equipment_with_its_spawn_and_then_each_change() {
    let mut app = equipped_app(EquipmentReplicationPlugin::default());
    let stand = app
        .world_mut()
        .spawn((stand(), wearing(EquipmentSlot::Head)))
        .id();
    let events = post_tick(&mut app);
    assert!(matches!(
        events[0],
        EntityEvent::Spawn(ReplicationData::Mob(MobReport::Spawn(_)))
    ));
    assert_eq!(events[1..], [worn(EquipmentSlot::Head)]);
    assert_eq!(post_tick(&mut app), []);

    app.world_mut()
        .entity_mut(stand)
        .insert(wearing(EquipmentSlot::Chest))
        .insert(wearing(EquipmentSlot::Feet));
    assert_eq!(
        post_tick(&mut app),
        [worn(EquipmentSlot::Feet)],
        "PLD-EQP-004: only the last value of a tick"
    );

    app.world_mut().entity_mut(stand).remove::<Equipment>();
    assert_eq!(
        post_tick(&mut app),
        [EntityEvent::Data(WornStacks::default().into())]
    );
}

#[test]
fn pld_eqp_003_equipment_from_before_the_network_id_comes_with_the_spawn() {
    let mut app = equipped_app(EquipmentReplicationPlugin::default());
    let entity = app.world_mut().spawn(wearing(EquipmentSlot::Head)).id();
    assert_eq!(post_tick(&mut app), []);

    app.world_mut().entity_mut(entity).insert(stand());
    let events = post_tick(&mut app);
    assert_eq!(events[1..], [worn(EquipmentSlot::Head)]);
}

#[test]
fn pld_eqp_008_two_writers_of_one_tick_keep_the_slots_of_each_other() {
    let mut app = equipped_app(EquipmentReplicationPlugin::default());
    let stand = app.world_mut().spawn(stand()).id();
    post_tick(&mut app);

    let mut commands = app.world_mut().commands();
    commands
        .entity(stand)
        .set_equipment_slot(EquipmentSlot::Head, Some(saddle()));
    commands
        .entity(stand)
        .set_equipment_slot(EquipmentSlot::Feet, Some(saddle()));
    app.world_mut().flush();
    let both = [
        (EquipmentSlot::Feet, saddle()),
        (EquipmentSlot::Head, saddle()),
    ];
    assert_eq!(post_tick(&mut app), [seen(&both)]);

    let mut commands = app.world_mut().commands();
    commands
        .entity(stand)
        .set_equipment_slot(EquipmentSlot::Head, Some(saddle()));
    app.world_mut().flush();
    assert_eq!(post_tick(&mut app), [], "the same stack reports nothing");
}

#[test]
fn pld_eqp_009_a_plugin_decides_what_the_viewers_see_of_a_stack() {
    let mut app = equipped_app(EquipmentReplicationPlugin {
        seen_stack: |slot, mut stack| {
            stack.retain(|entry| {
                !matches!(entry, PatchEntry::Value(value) if value.component() == CUSTOM_DATA)
            });
            (slot != EquipmentSlot::Head).then_some(stack)
        },
    });
    let mut equipment = wearing(EquipmentSlot::Head);
    equipment.set(EquipmentSlot::MainHand, Some(tagged(4)));
    let stand = app.world_mut().spawn((stand(), equipment.clone())).id();
    assert_eq!(post_tick(&mut app)[1..], [worn(EquipmentSlot::MainHand)]);
    assert_eq!(
        app.world().get::<Equipment>(stand),
        Some(&equipment),
        "the entity keeps its stacks"
    );
}

#[test]
fn pld_eqp_010_viewers_see_a_stack_over_the_limit_without_its_components() {
    let mut app = equipped_app(EquipmentReplicationPlugin::default());
    let mut equipment = Equipment::default();
    equipment.set(EquipmentSlot::Chest, Some(tagged(1000)));
    equipment.set(EquipmentSlot::Head, Some(tagged(131_071)));
    app.world_mut().spawn((stand(), equipment));
    assert_eq!(
        post_tick(&mut app)[1..],
        [seen(&[
            (EquipmentSlot::Chest, tagged(1000)),
            (EquipmentSlot::Head, saddle()),
        ])]
    );
}
