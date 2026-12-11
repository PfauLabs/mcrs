use mcrs_minecraft_gui_geometry::GuiRect;
use mcrs_minecraft_resource::ResourceLocation;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CreativeThumb {
    pub rect: GuiRect,
    pub sprite: ResourceLocation<'static>,
}
