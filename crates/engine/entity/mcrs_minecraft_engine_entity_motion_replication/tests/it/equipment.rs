use bevy_app::App;
use bevy_app::FixedPostUpdate;
use glam::DVec3;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_entity_motion::still_body;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::kind::ArmorStand;
use mcrs_minecraft_entity_visual::Equipment;
use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::{Count, ItemTemplate, Kind};
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::{test_item_table, test_registries};
use mcrs_minecraft_replication::{MobReport, ReplicationData, WornStacks};

use crate::motion::app;
use crate::still::{taken, tick};

fn saddle() -> ItemTemplate {
    ItemTemplate::new(Kind(Item::Saddle.id().number()), Count::ONE)
}

fn wearing(slot: EquipmentSlot) -> Equipment {
    let mut equipment = Equipment::default();
    equipment.set(slot, Some(saddle()));
    equipment
}

fn worn(slot: EquipmentSlot) -> EntityEvent<ReplicationData> {
    let items = test_item_table();
    let names = RegistryNames::new(test_registries(), &items);
    let stack = WireStack::write(Some(&saddle()), &names).unwrap();
    EntityEvent::Data(WornStacks::from_iter([(slot, stack)]).into())
}

fn post_tick(app: &mut App) -> Vec<EntityEvent<ReplicationData>> {
    let mut events = tick(app);
    app.world_mut().run_schedule(FixedPostUpdate);
    events.extend(taken(app));
    events
}

#[test]
fn pld_eqp_003_an_entity_reports_its_equipment_with_its_spawn_and_then_each_change() {
    let mut app = app(|blocks| blocks.stone);
    app.insert_resource(CurrentRegistries::new(test_registries().clone()))
        .insert_resource(test_item_table());
    let stand = app
        .world_mut()
        .spawn((
            ArmorStand,
            still_body(
                EntityUuid::from_u128(7),
                DVec3::new(0.5, 3.0, 0.5),
                OrientationState::default(),
            ),
            wearing(EquipmentSlot::Head),
        ))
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
