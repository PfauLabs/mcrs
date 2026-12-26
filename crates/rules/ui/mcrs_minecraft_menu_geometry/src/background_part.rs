use mcrs_minecraft_gui_geometry::GuiPoint;
use mcrs_minecraft_resource::ResourceLocation;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct BackgroundPart {
    pub texture: ResourceLocation<'static>,
    pub source: TextureRect,
    pub destination: GuiPoint,
    pub sheet: SheetSize,
}

impl BackgroundPart {
    #[must_use]
    pub const fn new(
        texture: ResourceLocation<'static>,
        source: TextureRect,
        destination: GuiPoint,
        sheet: SheetSize,
    ) -> Self {
        Self {
            texture,
            source,
            destination,
            sheet,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct TextureRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl TextureRect {
    #[must_use]
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct SheetSize {
    pub width: i32,
    pub height: i32,
}

impl SheetSize {
    pub const CONTAINER: Self = Self::new(256, 256);

    #[must_use]
    pub const fn new(width: i32, height: i32) -> Self {
        Self { width, height }
    }
}
