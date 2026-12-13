#![no_std]

extern crate alloc;

mod gate;
mod slot_access;
mod slot_policy;

pub use gate::{Gate, GateFn, GateId, GateQuery, SlotGateAppExt};
pub use slot_access::SlotAccess;
pub use slot_policy::SlotPolicy;
