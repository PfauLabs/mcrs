use crate::arithmetic;
use mcrs_minecraft_gui_geometry::{Alignment, GuiExtent, GuiRect, lerp};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LayoutCell {
    pub padding: Padding,
    pub alignment: Alignment,
}

impl LayoutCell {
    pub const CENTER: Self = Self {
        padding: Padding {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        alignment: Alignment::CENTER,
    };

    pub const TOP_CENTER: Self = Self {
        alignment: Alignment { x: 0.5, y: 0.0 },
        ..Self::CENTER
    };

    #[must_use]
    pub fn place(self, size: GuiExtent, area: GuiRect) -> GuiRect {
        let padding = self.padding;
        let right = area
            .width
            .saturating_sub(size.width)
            .saturating_sub(padding.right);
        let bottom = area
            .height
            .saturating_sub(size.height)
            .saturating_sub(padding.bottom);
        GuiRect::new(
            area.x
                .saturating_add(lerp(self.alignment.x, padding.left, right) as i32),
            area.y.saturating_add(arithmetic::round(lerp(
                self.alignment.y,
                padding.top,
                bottom,
            ))),
            size.width,
            size.height,
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Padding {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
