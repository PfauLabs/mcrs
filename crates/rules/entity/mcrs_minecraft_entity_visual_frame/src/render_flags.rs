#[cfg(feature = "bevy")]
use bevy_ecs::query::{Changed, Or};
use mcrs_minecraft_entity_value::{SpinAttacking, UsingItem};

pub(crate) type RenderFlagsQuery = (Option<&'static UsingItem>, Option<&'static SpinAttacking>);

#[cfg(feature = "bevy")]
pub type RenderFlagsChanged = Or<(Changed<UsingItem>, Changed<SpinAttacking>)>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RenderFlags {
    pub using_item: bool,
    pub spin_attacking: bool,
}

impl From<(Option<&UsingItem>, Option<&SpinAttacking>)> for RenderFlags {
    fn from((using_item, spin_attacking): (Option<&UsingItem>, Option<&SpinAttacking>)) -> Self {
        Self {
            using_item: using_item.is_some_and(|using| using.0),
            spin_attacking: spin_attacking.is_some_and(|spinning| spinning.0),
        }
    }
}
