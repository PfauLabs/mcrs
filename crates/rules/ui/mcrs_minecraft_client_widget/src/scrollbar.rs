use mcrs_minecraft_gui_geometry::GuiRect;

#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scrollbar {
    pub track: GuiRect,
    pub thumb: GuiRect,
}
