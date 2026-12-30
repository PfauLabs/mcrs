#[cfg(feature = "bevy")]
use bevy_ecs::query::{Changed, Or};
use mcrs_minecraft_entity_kind::FireImmune;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_entity_value::{
    CustomName, FallFlying, Invisible, OnFire, PlayerSprinting, ShiftKey, SpinAttacking, Swimming,
    UsingItem,
};

use crate::upside_down::is_upside_down;

pub(crate) type RenderFlagsQuery = RenderFlagsRow<'static>;

pub(crate) type RenderFlagsRow<'a> = (
    Option<&'a OnFire>,
    Option<&'a ShiftKey>,
    Option<&'a PlayerSprinting>,
    Option<&'a Swimming>,
    Option<&'a Invisible>,
    Option<&'a FallFlying>,
    Option<&'a UsingItem>,
    Option<&'a SpinAttacking>,
    Option<&'a CustomName>,
);

#[cfg(feature = "bevy")]
pub(crate) type RenderFlagsChanged = Or<(
    Changed<OnFire>,
    Changed<ShiftKey>,
    Changed<PlayerSprinting>,
    Changed<Swimming>,
    Changed<Invisible>,
    Changed<FallFlying>,
    Changed<UsingItem>,
    Changed<SpinAttacking>,
    Changed<CustomName>,
)>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RenderFlags {
    pub on_fire: bool,
    pub sneaking: bool,
    pub sprinting: bool,
    pub swimming: bool,
    pub invisible: bool,
    pub fall_flying: bool,
    pub using_item: bool,
    pub spin_attacking: bool,
    pub upside_down: bool,
}

#[must_use]
pub fn draws_fire(kind: EntityType, on_fire: bool) -> bool {
    on_fire && !FireImmune::of(kind).0
}

impl From<RenderFlagsRow<'_>> for RenderFlags {
    fn from(
        (
            on_fire,
            shift_key,
            sprinting,
            swimming,
            invisible,
            fall_flying,
            using_item,
            spin_attacking,
            custom_name,
        ): RenderFlagsRow<'_>,
    ) -> Self {
        Self {
            on_fire: on_fire.is_some_and(|held| held.0),
            sneaking: shift_key.is_some_and(|held| held.0),
            sprinting: sprinting.is_some_and(|held| held.0),
            swimming: swimming.is_some_and(|held| held.0),
            invisible: invisible.is_some_and(|held| held.0),
            fall_flying: fall_flying.is_some_and(|held| held.0),
            using_item: using_item.is_some_and(|held| held.0),
            spin_attacking: spin_attacking.is_some_and(|held| held.0),
            upside_down: is_upside_down(custom_name),
        }
    }
}
