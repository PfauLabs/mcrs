use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_app::Update;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::{any_with_component, on_message};
use mcrs_minecraft_engine_damage::DamageSet;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_health::Died;
use mcrs_minecraft_engine_health::Dying;
use mcrs_minecraft_engine_health::HealthSet;
use mcrs_minecraft_engine_health::RespawnRequest;
use mcrs_minecraft_engine_player_death::PlayerDeathSet;
use mcrs_minecraft_engine_player_flow::InboundPlayerDespawnSet;
use mcrs_minecraft_engine_shared::InboundPlayerDespawn;
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_player_holders::EnchantmentEffectsPlugin;
use mcrs_minecraft_vanilla_item_launch::PlayerDropSet;

use crate::close_menu_at_death::close_menu_at_death;
use crate::drop_held_stacks::drop_held_at_departure;
use crate::drop_held_stacks::drop_held_at_removal;
use crate::drop_held_stacks::drop_held_at_respawn;
use crate::drop_inventory::drop_inventory;

#[derive(Clone, Copy, Debug, Default)]
pub struct DeathDropsPlugin;

impl Plugin for DeathDropsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameRules>();
        if !app.is_plugin_added::<EnchantmentEffectsPlugin>() {
            app.add_plugins(EnchantmentEffectsPlugin);
        }
        app.add_message::<Died>()
            .add_message::<RespawnRequest>()
            .add_message::<InboundPlayerDespawn>()
            .configure_sets(
                FixedUpdate,
                PlayerDropSet
                    .in_set(TickSet::WorldWrite)
                    .after_ignore_deferred(DamageSet::Report)
                    .before_ignore_deferred(PlayerDeathSet::Respawn),
            )
            .add_systems(
                FixedUpdate,
                (
                    close_menu_at_death
                        .run_if(on_message::<Died>)
                        .before(PlayerDeathSet::Notify),
                    (
                        drop_inventory.run_if(on_message::<Died>),
                        drop_held_at_respawn.run_if(on_message::<RespawnRequest>),
                    )
                        .chain_ignore_deferred(),
                )
                    .chain()
                    .in_set(PlayerDropSet),
            )
            .add_systems(
                FixedUpdate,
                drop_held_at_removal
                    .run_if(any_with_component::<Dying>)
                    .in_set(HealthSet::PlayerTick)
                    .after_ignore_deferred(HealthSet::PlayerCount),
            )
            .add_systems(
                Update,
                drop_held_at_departure
                    .run_if(on_message::<InboundPlayerDespawn>)
                    .in_set(InboundPlayerDespawnSet::Drop),
            );
    }
}
