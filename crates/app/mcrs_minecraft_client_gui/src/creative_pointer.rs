use bevy::math::DVec2;

use mcrs_minecraft_gui_scene::GuiSize;

#[derive(Clone, Copy, Debug)]
pub(crate) struct CreativePointer {
    pub(crate) size: GuiSize,
    pub(crate) mouse: DVec2,
}
