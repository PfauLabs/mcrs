use bevy::prelude::*;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldScreen {
    List,
    Dialog,
}
