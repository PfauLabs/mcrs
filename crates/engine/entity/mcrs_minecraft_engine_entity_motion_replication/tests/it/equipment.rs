use bevy_app::App;
use bevy_app::FixedPostUpdate;
use bevy_ecs::bundle::Bundle;
use bevy_ecs::entity::Entity;
use glam::DVec3;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
use mcrs_minecraft_engine_dimension::DimensionPlugins;
use mcrs_minecraft_engine_entity::{EquipmentCommandsExt, EquipmentLook, SlotLook};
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
use mcrs_minecraft_replication::{MobReport, ReplicationData, SeenStacks};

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
    EntityEvent::Data(SeenStacks::from_iter(stacks).into())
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

fn equipped_app() -> App {
    let mut app = app(|blocks| blocks.stone);
    app.insert_resource(CurrentRegistries::new(test_registries().clone()))
        .insert_resource(test_item_table())
        .add_plugins(EquipmentReplicationPlugin);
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
    let mut app = equipped_app();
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
        [EntityEvent::Data(SeenStacks::default().into())]
    );
}

#[test]
fn pld_eqp_003_equipment_from_before_the_network_id_comes_with_the_spawn() {
    let mut app = equipped_app();
    let entity = app.world_mut().spawn(wearing(EquipmentSlot::Head)).id();
    assert_eq!(post_tick(&mut app), []);

    app.world_mut().entity_mut(entity).insert(stand());
    let events = post_tick(&mut app);
    assert_eq!(events[1..], [worn(EquipmentSlot::Head)]);
}

#[test]
fn pld_eqp_008_two_writers_of_one_tick_keep_the_slots_of_each_other() {
    let mut app = equipped_app();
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

fn set_looks(app: &mut App, entity: Entity, looks: &[(EquipmentSlot, Option<SlotLook>)]) {
    let mut commands = app.world_mut().commands();
    for (slot, look) in looks {
        commands
            .entity(entity)
            .set_equipment_look(*slot, look.clone());
    }
    app.world_mut().flush();
}

#[test]
fn pld_eqp_009_the_viewers_see_the_look_of_a_slot_and_the_worn_stack_without_one() {
    let mut app = equipped_app();
    let worn_head = wearing(EquipmentSlot::Head);
    let stand = app.world_mut().spawn((stand(), worn_head.clone())).id();
    post_tick(&mut app);

    let hat = SlotLook::Stack(tagged(4));
    set_looks(
        &mut app,
        stand,
        &[
            (EquipmentSlot::Head, Some(SlotLook::Empty)),
            (EquipmentSlot::Feet, Some(hat)),
        ],
    );
    let boots = (EquipmentSlot::Feet, tagged(4));
    assert_eq!(
        post_tick(&mut app),
        [seen(std::slice::from_ref(&boots))],
        "an empty look hides a stack, and a look needs no worn stack"
    );
    assert_eq!(app.world().get::<Equipment>(stand), Some(&worn_head));

    set_looks(&mut app, stand, &[(EquipmentSlot::Head, None)]);
    let restored = seen(&[boots, (EquipmentSlot::Head, saddle())]);
    assert_eq!(post_tick(&mut app), [restored]);
    set_looks(&mut app, stand, &[(EquipmentSlot::Head, None)]);
    assert_eq!(post_tick(&mut app), [], "the same look reports nothing");

    let body = |look| (EquipmentSlot::Body, Some(look));
    let [hidden, shown] = [SlotLook::Empty, SlotLook::Stack(saddle())].map(body);
    set_looks(&mut app, stand, &[hidden.clone(), shown.clone()]);
    let with_body = seen(&[
        (EquipmentSlot::Feet, tagged(4)),
        (EquipmentSlot::Head, saddle()),
        (EquipmentSlot::Body, saddle()),
    ]);
    assert_eq!(post_tick(&mut app), [with_body], "the last write of a tick");
    set_looks(&mut app, stand, &[shown, hidden]);
    let without_body = seen(&[
        (EquipmentSlot::Feet, tagged(4)),
        (EquipmentSlot::Head, saddle()),
    ]);
    assert_eq!(post_tick(&mut app), [without_body]);
    set_looks(&mut app, stand, &[(EquipmentSlot::Body, None)]);
    post_tick(&mut app);

    set_looks(&mut app, stand, &[(EquipmentSlot::Feet, None)]);
    assert_eq!(post_tick(&mut app), [worn(EquipmentSlot::Head)]);
    assert!(
        !app.world().entity(stand).contains::<EquipmentLook>(),
        "the last look takes the component with it"
    );
}

#[test]
fn pld_eqp_009_a_look_from_before_the_network_id_comes_with_the_spawn() {
    let mut app = equipped_app();
    let entity = app.world_mut().spawn_empty().id();
    let look = Some(SlotLook::Stack(saddle()));
    set_looks(&mut app, entity, &[(EquipmentSlot::Head, look)]);
    assert_eq!(post_tick(&mut app), []);

    app.world_mut().entity_mut(entity).insert(stand());
    let events = post_tick(&mut app);
    assert_eq!(events[1..], [worn(EquipmentSlot::Head)]);
}

fn wire_size(stack: &ItemTemplate) -> usize {
    let items = test_item_table();
    let names = RegistryNames::new(test_registries(), &items);
    let wire = WireStack::write(Some(stack), &names).unwrap();
    wire.bytes().len()
}

#[test]
fn pld_eqp_010_viewers_see_a_stack_over_the_limit_without_its_components() {
    let fits = tagged(131_071 - wire_size(&tagged(0)));
    let too_large = tagged(131_072 - wire_size(&tagged(0)));
    assert_eq!([&fits, &too_large].map(wire_size), [131_071, 131_072]);
    let mut app = equipped_app();
    let mut equipment = Equipment::default();
    equipment.set(EquipmentSlot::Chest, Some(fits.clone()));
    equipment.set(EquipmentSlot::Head, Some(too_large));
    app.world_mut().spawn((stand(), equipment));
    assert_eq!(
        post_tick(&mut app)[1..],
        [seen(&[
            (EquipmentSlot::Chest, fits),
            (EquipmentSlot::Head, saddle()),
        ])]
    );
}
