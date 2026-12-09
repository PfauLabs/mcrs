use bevy_app::App;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_item::RegisterError;
use mcrs_minecraft_engine_slot_gate::GateQuery;
use mcrs_minecraft_engine_slot_gate::SlotGateAppExt;
use mcrs_minecraft_inventory_transaction::Filter;

#[test]
#[cfg_attr(miri, ignore = "65,535 registrations run past the timeout under Miri")]
fn the_gate_table_holds_65535_gates() {
    let mut app = App::new();
    let permits = |_: &World, _: &GateQuery| Filter::Permits;
    for _ in 0..u16::MAX {
        app.register_slot_gate(permits).unwrap();
    }

    assert_eq!(
        app.register_slot_gate(permits),
        Err(RegisterError::GateTableFull)
    );
}
