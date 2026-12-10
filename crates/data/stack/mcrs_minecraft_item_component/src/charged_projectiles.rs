use alloc::vec::Vec;

use crate::ItemTemplate;
use crate::entity_form::EntityForm;

#[derive(Clone, Debug, Default, PartialEq, Hash)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct ChargedProjectiles(pub Vec<ItemTemplate>);

impl ChargedProjectiles {
    pub const MAX_PROJECTILES: usize = 1024;
}

impl EntityForm for ChargedProjectiles {}
