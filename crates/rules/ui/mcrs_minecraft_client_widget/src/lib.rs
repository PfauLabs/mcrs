#![no_std]

extern crate alloc;

mod button_sprite;
mod gui_input;
mod gui_key;
mod icon_form;
mod input_device;
mod overflow;
mod pointer_button;
mod widget;
mod widget_kind;
mod widget_placement;
mod widget_sprite;
mod widget_value;
mod widgets;

pub use button_sprite::ButtonSprite;
pub use gui_input::GuiInput;
pub use gui_key::GuiKey;
pub use icon_form::IconForm;
pub use input_device::InputDevice;
pub use overflow::Overflow;
pub use pointer_button::PointerButton;
pub use widget::{AreaSlot, TooltipDelay, Widget};
pub use widget_kind::WidgetKind;
pub use widget_placement::WidgetPlacement;
pub use widget_sprite::WidgetSprite;
pub use widget_value::WidgetValue;
pub use widgets::{
    DOUBLE_CLICK_MS, PointerPress, PointerShape, TabSprite, WidgetPushError, Widgets,
};
