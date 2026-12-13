use mcrs_minecraft_gui_geometry::GuiPoint;
use mcrs_minecraft_resource::ResourceLocation;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct BackgroundPart {
    pub texture: ResourceLocation<'static>,
    pub source: TextureRect,
    pub destination: GuiPoint,
}

impl BackgroundPart {
    #[must_use]
    pub const fn new(
        texture: ResourceLocation<'static>,
        source: TextureRect,
        destination: GuiPoint,
    ) -> Self {
        Self {
            texture,
            source,
            destination,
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
