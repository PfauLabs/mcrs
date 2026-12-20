use bevy::prelude::*;
use mcrs_minecraft_item_tooltip::EnchantmentTooltips;
use mcrs_minecraft_registries::CurrentRegistries;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemTooltipPlugin;

impl Plugin for ItemTooltipPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EnchantmentTooltips>().add_systems(
            PreUpdate,
            derive_enchantment_tooltips.run_if(resource_exists_and_changed::<CurrentRegistries>),
        );
    }
}

fn derive_enchantment_tooltips(
    registries: Res<CurrentRegistries>,
    mut tooltips: ResMut<EnchantmentTooltips>,
) {
    tooltips.set_if_neq(EnchantmentTooltips::new(
        &registries,
        |enchantment, error| {
            warn!(
                %error,
                %enchantment,
                "enchantment description failed to resolve; using its id"
            );
        },
    ));
}
