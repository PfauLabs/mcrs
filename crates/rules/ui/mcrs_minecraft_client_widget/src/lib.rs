#![no_std]

extern crate alloc;

mod gui_input;
mod gui_key;
mod pointer_button;
mod widget;
mod widget_draw;
mod widget_kind;
mod widget_value;
mod widgets;

pub use gui_input::{GuiInput, InputDevice};
pub use gui_key::GuiKey;
pub use pointer_button::PointerButton;
pub use widget::{AreaSlot, TooltipDelay, Widget};
pub use widget_draw::{ButtonSprite, WidgetPlacement, WidgetSprite};
pub use widget_kind::{IconForm, Overflow, WidgetKind};
pub use widget_value::WidgetValue;
pub use widgets::{
    DOUBLE_CLICK_MS, PointerPress, PointerShape, TabSprite, WidgetPushError, Widgets,
};
