use bevy::prelude::{Entity, Message};

use mcrs_minecraft_widget_kernel::WidgetEvent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MenuEventKind {
    Widget(WidgetEvent),
    CloseRequested,
    Confirmed,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuEvent {
    pub screen: Entity,
    pub kind: MenuEventKind,
}
