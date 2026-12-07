use glam::IVec2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct GuiPoint {
    pub x: i32,
    pub y: i32,
}

impl GuiPoint {
    #[must_use]
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    #[must_use]
    pub const fn ivec2(self) -> IVec2 {
        IVec2::new(self.x, self.y)
    }
}
