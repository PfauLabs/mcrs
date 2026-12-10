use bevy_app::App;
use mcrs_minecraft_engine_item::RegisterError;

use crate::GateFn;
use crate::GateId;
use crate::slot_gates::SlotGates;

pub trait SlotGateAppExt {
    fn register_slot_gate(&mut self, gate: GateFn) -> Result<GateId, RegisterError>;
}

impl SlotGateAppExt for App {
    fn register_slot_gate(&mut self, gate: GateFn) -> Result<GateId, RegisterError> {
        let mut gates = self.world_mut().get_resource_or_init::<SlotGates>();
        gates.register(gate)
    }
}
