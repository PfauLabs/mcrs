use mcrs_minecraft_gui_geometry::GuiRect;

#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidgetPlacement {
    Screen,
    Area { clip: GuiRect, shift: i32 },
    Hidden,
}
