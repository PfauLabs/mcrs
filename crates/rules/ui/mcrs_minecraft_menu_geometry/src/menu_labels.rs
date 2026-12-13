use mcrs_minecraft_gui_geometry::GuiPoint;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct MenuLabels {
    pub title: TitlePosition,
    pub player_inventory: GuiPoint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TitlePosition {
    Left(GuiPoint),
    Centred { y: i32 },
}
