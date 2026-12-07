use core::hash::Hash;
use core::hash::Hasher;

use mcrs_minecraft_text::Text;

use crate::entity_form::EntityForm;

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
pub struct CustomName(pub Text);

impl Hash for CustomName {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u8(0);
    }
}

impl EntityForm for CustomName {}
