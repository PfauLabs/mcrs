use crate::child::Child;
use mcrs_minecraft_gui_geometry::GuiExtent;
use mcrs_minecraft_gui_geometry::GuiRect;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame<'a> {
    pub min_size: GuiExtent,
    pub children: &'a [Child],
}

impl<'a> Frame<'a> {
    #[must_use]
    pub fn size(self) -> GuiExtent {
        self.children.iter().fold(self.min_size, |size, child| {
            let cell = child.cell_size();
            GuiExtent::new(size.width.max(cell.width), size.height.max(cell.height))
        })
    }

    pub fn rects(self, x: i32, y: i32) -> impl Iterator<Item = GuiRect> + 'a {
        let size = self.size();
        let area = GuiRect::new(x, y, size.width, size.height);
        self.children
            .iter()
            .map(move |child| child.cell.place(child.size, area))
    }
}
