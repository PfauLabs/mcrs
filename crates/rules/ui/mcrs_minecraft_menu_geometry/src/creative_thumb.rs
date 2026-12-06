use mcrs_minecraft_client_widget::GuiRect;
use mcrs_minecraft_resource::ResourceLocation;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CreativeThumb {
    pub rect: GuiRect,
    pub sprite: ResourceLocation<'static>,
}
