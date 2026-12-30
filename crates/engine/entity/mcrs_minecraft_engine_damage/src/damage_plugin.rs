use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::{any_with_component, resource_exists_and_changed};
use bevy_ecs::system::IntoSystem;
use mcrs_minecraft_damage::{DamageTypeRules, HurtBy};
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_entity::EntityIndexPlugin;
use mcrs_minecraft_engine_entity_motion_state::MotionPass;
use mcrs_minecraft_engine_health::{HealthPlugin, HealthSet};
use mcrs_minecraft_engine_tick::{CommandSettle, GameTickSystems, SettleSet, TickSet};
use mcrs_minecraft_registries::CurrentRegistries;

use crate::DamageSet;
use crate::Damaged;
use crate::PendingHits;
use crate::apply_hits::ApplyOrder;
use crate::apply_hits::{apply_command_hits, apply_hits};
use crate::bake_damage_types::{ImmunityTable, bake_damage_types, bake_immunity};
use crate::forget_attackers::{forget_attacker_of_old_life, forget_attackers};
use crate::pending_hits::{CommandHits, drop_hits_of_old_life, has_command_hits, has_pending_hits};

#[derive(Clone, Copy, Debug, Default)]
pub struct DamagePlugin;

impl Plugin for DamagePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameRules>();
        if !app.is_plugin_added::<HealthPlugin>() {
            app.add_plugins(HealthPlugin);
        }
        if !app.is_plugin_added::<EntityIndexPlugin>() {
            app.add_plugins(EntityIndexPlugin);
        }
        app.init_resource::<GameTime>();
        app.init_resource::<PendingHits>();
        app.init_resource::<CommandHits>();
        app.init_resource::<DamageTypeRules>();
        app.init_resource::<ImmunityTable>();
        app.add_message::<Damaged>();
        app.add_observer(drop_hits_of_old_life)
            .add_observer(forget_attacker_of_old_life);
        order_hits(app);
        add_command_settle(app);
        app.add_systems(
            FixedUpdate,
            (
                (bake_damage_types, bake_immunity)
                    .run_if(resource_exists_and_changed::<CurrentRegistries>)
                    .in_set(TickSet::DomainInput),
                apply_hits
                    .with_input(ApplyOrder::Queue)
                    .run_if(has_pending_hits)
                    .in_set(DamageSet::PacketApply),
                apply_hits
                    .with_input(ApplyOrder::Target)
                    .run_if(has_pending_hits)
                    .in_set(DamageSet::Apply),
                apply_hits
                    .with_input(ApplyOrder::Target)
                    .run_if(has_pending_hits)
                    .in_set(DamageSet::PlayerApply),
                forget_attackers
                    .run_if(any_with_component::<HurtBy>)
                    .after_ignore_deferred(HealthSet::Requests)
                    .in_set(TickSet::WorldWrite),
            ),
        );
    }
}

fn order_hits(app: &mut App) {
    app.configure_sets(
        FixedUpdate,
        (
            DamageSet::PacketCollect,
            DamageSet::PacketFilter,
            DamageSet::PacketApply,
            DamageSet::PacketReport,
        )
            .chain_ignore_deferred()
            .in_set(TickSet::ClientInput)
            .after_ignore_deferred(HealthSet::PacketRequests),
    );
    app.configure_sets(
        FixedUpdate,
        (DamageSet::Collect, DamageSet::Filter, DamageSet::Apply)
            .chain_ignore_deferred()
            .in_set(TickSet::WorldWrite)
            .in_set(GameTickSystems)
            .after(MotionPass)
            .before_ignore_deferred(HealthSet::PlayerTick),
    );
    app.configure_sets(
        FixedUpdate,
        DamageSet::CollectCrowds.in_set(DamageSet::Collect),
    );
    app.configure_sets(
        FixedUpdate,
        (
            DamageSet::PlayerCollect,
            DamageSet::PlayerFilter,
            DamageSet::PlayerApply,
        )
            .chain_ignore_deferred()
            .in_set(HealthSet::PlayerTick)
            .after_ignore_deferred(HealthSet::PlayerCooldown)
            .before(HealthSet::PlayerCount),
    );
    app.configure_sets(
        FixedUpdate,
        DamageSet::Report
            .in_set(TickSet::WorldWrite)
            .after_ignore_deferred(HealthSet::PlayerTick)
            .before(HealthSet::Requests),
    );
}

fn add_command_settle(app: &mut App) {
    app.configure_sets(
        CommandSettle,
        (
            (DamageSet::PacketFilter, DamageSet::PacketApply)
                .chain()
                .in_set(SettleSet::Hits),
            DamageSet::PacketReport.in_set(SettleSet::Report),
        ),
    );
    app.add_systems(
        CommandSettle,
        apply_command_hits
            .run_if(has_command_hits)
            .in_set(DamageSet::PacketApply),
    );
}
