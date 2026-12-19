use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_app::Update;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::resource_exists_and_changed;
use bevy_ecs::system::IntoSystem;
use mcrs_minecraft_damage::DamageTypeRules;
use mcrs_minecraft_engine_entity_motion_state::MotionPass;
use mcrs_minecraft_engine_tick::{CommandSettle, GameTickSystems, SettleSet, TickSet};
use mcrs_minecraft_registries::CurrentRegistries;

use crate::DamageSet;
use crate::Damaged;
use crate::Died;
use crate::HealthRequest;
use crate::PendingHits;
use crate::RespawnRequest;
use crate::apply_hits::ApplyOrder;
use crate::apply_hits::{apply_command_hits, apply_hits};
use crate::bake_damage_types::bake_damage_types;
use crate::count_timers::{
    count_player_timers, count_timers, has_other_timers, has_player_timers, tick_player_cooldown,
};
use crate::health::TimerWork;
use crate::health_request::{apply_health_requests, has_health_requests};
use crate::pending_hits::{CommandHits, has_command_hits, has_pending_hits};

#[derive(Clone, Copy, Debug, Default)]
pub struct HealthRequestPlugin;

impl Plugin for HealthRequestPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<HealthRequest>();
        app.add_systems(
            Update,
            apply_health_requests
                .run_if(has_health_requests)
                .in_set(DamageSet::FrameRequests),
        );
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DamagePlugin;

impl Plugin for DamagePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PendingHits>();
        app.init_resource::<CommandHits>();
        app.init_resource::<DamageTypeRules>();
        app.init_resource::<TimerWork>();
        app.add_message::<Damaged>();
        app.add_message::<Died>();
        app.add_message::<HealthRequest>();
        app.add_message::<RespawnRequest>();
        app.configure_sets(
            FixedUpdate,
            (
                DamageSet::PacketRequests,
                DamageSet::PacketCollect,
                DamageSet::PacketFilter,
                DamageSet::PacketApply,
                DamageSet::PacketReport,
            )
                .chain()
                .after(TickSet::ClientInput)
                .before(TickSet::Simulate),
        );
        app.configure_sets(
            FixedUpdate,
            DamageSet::Count
                .after(DamageSet::PacketReport)
                .before(TickSet::Simulate)
                .before(MotionPass)
                .in_set(GameTickSystems),
        );
        app.configure_sets(
            FixedUpdate,
            (
                DamageSet::Collect,
                DamageSet::Filter,
                DamageSet::Apply,
                DamageSet::Report,
            )
                .chain()
                .in_set(TickSet::WorldWrite)
                .in_set(GameTickSystems)
                .after(MotionPass),
        );
        app.configure_sets(
            FixedUpdate,
            (
                DamageSet::PlayerCooldown,
                DamageSet::PlayerCount,
                DamageSet::Requests,
            )
                .chain()
                .in_set(TickSet::WorldWrite)
                .after(DamageSet::Report),
        );
        add_command_settle(app);
        app.add_systems(
            FixedUpdate,
            (
                bake_damage_types
                    .run_if(resource_exists_and_changed::<CurrentRegistries>)
                    .in_set(TickSet::DomainInput),
                apply_health_requests
                    .run_if(has_health_requests)
                    .in_set(DamageSet::PacketRequests),
                apply_hits
                    .with_input(ApplyOrder::Queue)
                    .run_if(has_pending_hits)
                    .in_set(DamageSet::PacketApply),
                count_timers
                    .run_if(has_other_timers)
                    .in_set(DamageSet::Count),
                apply_hits
                    .with_input(ApplyOrder::Target)
                    .run_if(has_pending_hits)
                    .in_set(DamageSet::Apply),
                tick_player_cooldown
                    .run_if(has_player_timers)
                    .in_set(DamageSet::PlayerCooldown),
                count_player_timers
                    .run_if(has_player_timers)
                    .in_set(DamageSet::PlayerCount),
                apply_health_requests
                    .run_if(has_health_requests)
                    .in_set(DamageSet::Requests),
            ),
        );
    }
}

fn add_command_settle(app: &mut App) {
    app.configure_sets(
        CommandSettle,
        (
            DamageSet::PacketRequests.in_set(SettleSet::Health),
            (DamageSet::PacketFilter, DamageSet::PacketApply).in_set(SettleSet::Hits),
            DamageSet::PacketReport.in_set(SettleSet::Report),
        ),
    );
    app.configure_sets(
        CommandSettle,
        (
            DamageSet::PacketRequests,
            DamageSet::PacketFilter,
            DamageSet::PacketApply,
            DamageSet::PacketReport,
        )
            .chain(),
    );
    app.add_systems(
        CommandSettle,
        (
            apply_health_requests
                .run_if(has_health_requests)
                .in_set(DamageSet::PacketRequests),
            apply_command_hits
                .run_if(has_command_hits)
                .in_set(DamageSet::PacketApply),
        ),
    );
}
