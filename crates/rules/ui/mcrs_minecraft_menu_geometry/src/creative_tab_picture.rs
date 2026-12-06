use mcrs_minecraft_client_widget::GuiPoint;
use mcrs_minecraft_client_widget::GuiRect;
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
