use bevy_ecs::resource::Resource;
use mcrs_minecraft_engine_item_request::RequestSource;

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ClickSource(pub(crate) RequestSource);

#[derive(Clone, Copy)]
pub(crate) enum ClickPurpose {
    Click = 0,
    Hand = 1,
    Creative = 2,
}

impl ClickPurpose {
    pub(crate) const fn serial(self) -> u32 {
        self as u32
    }
}
