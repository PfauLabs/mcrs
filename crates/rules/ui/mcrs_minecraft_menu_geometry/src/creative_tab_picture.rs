use mcrs_minecraft_gui_geometry::GuiPoint;
use mcrs_minecraft_gui_geometry::GuiRect;
use mcrs_minecraft_resource::ResourceLocation;

use crate::CreativeTab;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct CreativeTabPicture {
    pub tab: CreativeTab,
    pub area: GuiRect,
    pub sprite: ResourceLocation<'static>,
    pub icon: GuiPoint,
}
