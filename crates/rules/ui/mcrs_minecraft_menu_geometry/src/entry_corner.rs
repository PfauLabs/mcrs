use mcrs_minecraft_gui_geometry::GuiPoint;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EntryCorner {
    pub index: u16,
    pub corner: GuiPoint,
}
