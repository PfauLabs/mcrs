use bevy_ecs::resource::Resource;

use crate::RequestSource;

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct InventoryRequests {
    pub source: RequestSource,
}
