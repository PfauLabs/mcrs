#![no_std]

extern crate alloc;

mod in_slot;
mod selected;
mod slot_changed;
mod slot_ref;
mod slot_resend;
mod slots;

pub use in_slot::InSlot;
pub use in_slot::touch;
pub use selected::Selected;
pub use slot_changed::SlotChanged;
pub use slot_changed::write_slot_changed;
pub use slot_ref::SlotRef;
pub use slot_resend::SlotResend;
pub use slots::Occupant;
pub use slots::Slots;
