use alloc::vec::Vec;

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_item::RegisterError;
use mcrs_minecraft_engine_slots::SlotRef;
use mcrs_minecraft_inventory_transaction::Filter;

pub type GateFn = fn(&World, &GateQuery) -> Filter;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GateId(pub(crate) u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GateQuery {
    pub slot: SlotRef,
    pub actor: Entity,
    pub stack: Entity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gate {
    Permits,
    Refuses,
    Ask(GateId),
}

impl Gate {
    #[must_use]
    pub fn answer(self, world: &World, query: &GateQuery) -> Filter {
        match self {
            Self::Permits => Filter::Permits,
            Self::Refuses => Filter::Refuses,
            Self::Ask(id) => {
                let function = world
                    .get_resource::<SlotGates>()
                    .and_then(|gates| gates.get(id));
                function.map_or(Filter::Refuses, |function| function(world, query))
            }
        }
    }
}

#[derive(Resource, Default)]
struct SlotGates {
    gates: Vec<GateFn>,
}

impl SlotGates {
    fn register(&mut self, gate: GateFn) -> Result<GateId, RegisterError> {
        let index = u16::try_from(self.gates.len())
            .ok()
            .filter(|&index| index < u16::MAX)
            .ok_or(RegisterError::GateTableFull)?;
        self.gates.push(gate);
        Ok(GateId(index))
    }

    fn get(&self, id: GateId) -> Option<GateFn> {
        self.gates.get(usize::from(id.0)).copied()
    }
}

pub trait SlotGateAppExt {
    fn register_slot_gate(&mut self, gate: GateFn) -> Result<GateId, RegisterError>;
}

impl SlotGateAppExt for App {
    fn register_slot_gate(&mut self, gate: GateFn) -> Result<GateId, RegisterError> {
        let mut gates = self.world_mut().get_resource_or_init::<SlotGates>();
        gates.register(gate)
    }
}
