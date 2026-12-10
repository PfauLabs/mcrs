use bevy_ecs::resource::Resource;
use mcrs_minecraft_engine_item_request::RequestSource;

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct InventoryRequests {
    pub source: RequestSource,
}
