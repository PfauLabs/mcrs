extern crate alloc;

mod client_view;
mod slot_view;
mod state_id;

pub use client_view::{ClientView, ViewSlot};
pub use slot_view::SlotView;
pub use state_id::{ClickSync, StateId};
