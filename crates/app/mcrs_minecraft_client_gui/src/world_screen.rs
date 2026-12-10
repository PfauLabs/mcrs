use bevy::prelude::*;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WorldScreen {
    List,
    Dialog,
}
