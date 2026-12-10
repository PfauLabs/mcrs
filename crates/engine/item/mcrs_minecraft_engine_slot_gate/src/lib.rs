#![no_std]

extern crate alloc;

mod gate;
mod gate_fn;
mod gate_id;
mod gate_query;
mod slot_access;
mod slot_gate_app_ext;
mod slot_gates;
mod slot_policy;

pub use gate::Gate;
pub use gate_fn::GateFn;
pub use gate_id::GateId;
pub use gate_query::GateQuery;
pub use slot_access::SlotAccess;
pub use slot_gate_app_ext::SlotGateAppExt;
pub use slot_policy::SlotPolicy;
