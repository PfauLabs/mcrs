use crate::child::Child;
use mcrs_minecraft_gui_geometry::Axis;
use mcrs_minecraft_gui_geometry::GuiExtent;
use mcrs_minecraft_gui_geometry::GuiRect;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stack<'a> {
    axis: Axis,
    gap: i32,
    children: &'a [Child],
}

impl<'a> Stack<'a> {
    #[must_use]
    pub const fn row(gap: i32, children: &'a [Child]) -> Self {
        Self {
            axis: Axis::Horizontal,
            gap,
            children,
        }
    }

    #[must_use]
    pub const fn column(gap: i32, children: &'a [Child]) -> Self {
        Self {
            axis: Axis::Vertical,
            gap,
            children,
        }
    }

    #[must_use]
    pub fn size(self) -> GuiExtent {
        let gaps = i32::try_from(self.children.len().saturating_sub(1)).unwrap_or(i32::MAX);
        let length = self
            .children
            .iter()
            .map(|child| child.cell_size().along(self.axis))
            .fold(self.gap.saturating_mul(gaps), i32::saturating_add);
        let cross = self.cross();
        match self.axis {
            Axis::Horizontal => GuiExtent::new(length, cross),
            Axis::Vertical => GuiExtent::new(cross, length),
        }
    }

    pub fn rects(self, x: i32, y: i32) -> impl Iterator<Item = GuiRect> + 'a {
        let Self { axis, gap, .. } = self;
        let cross = self.cross();
        let mut start: i32 = 0;
        self.children.iter().map(move |child| {
            let length = child.cell_size().along(axis);
            let area = match axis {
                Axis::Horizontal => GuiRect::new(x.saturating_add(start), y, length, cross),
                Axis::Vertical => GuiRect::new(x, y.saturating_add(start), cross, length),
            };
            start = start.saturating_add(length).saturating_add(gap);
            child.cell.place(child.size, area)
        })
    }

    fn cross(self) -> i32 {
        self.children
            .iter()
            .map(|child| child.cell_size().along(self.axis.cross()))
            .fold(0, i32::max)
    }
}
