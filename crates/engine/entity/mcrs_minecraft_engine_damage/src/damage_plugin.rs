use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_app::Update;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::{
    any_with_component, on_message, resource_exists_and_changed,
};
use bevy_ecs::system::IntoSystem;
use mcrs_minecraft_damage::{Air, DamageTypeRules, HurtBy};
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_data::EntityDataAppExt;
use mcrs_minecraft_engine_entity_motion_state::MotionPass;
use mcrs_minecraft_engine_mob::MobPlugin;
use mcrs_minecraft_engine_mob_attributes::{AttributeChanged, MobAttributesPlugin};
use mcrs_minecraft_engine_tick::{
    CommandSettle, GameTickSystems, SettleSet, TickSet, messages_pending, tick_runs_normally,
};
use mcrs_minecraft_entity_kind::LivingKind;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol_field::entity_data_index as index;
use mcrs_minecraft_registries::CurrentRegistries;

use crate::DamageSet;
use crate::Damaged;
use crate::Died;
use crate::HealthRequest;
use crate::PendingHits;
use crate::RespawnRequest;
use crate::apply_hits::ApplyOrder;
use crate::apply_hits::{apply_command_hits, apply_hits};
use crate::bake_damage_types::{ImmunityTable, bake_damage_types, bake_immunity};
use crate::count_timers::{
    cool_players, count_player_timers, count_timers, has_other_timers, has_player_timers,
};
use crate::forget_attackers::forget_attackers;
use crate::health::TimerWork;
use crate::health_request::{ClampCursor, apply_health_requests, clamp_health};
use crate::pending_hits::{CommandHits, has_command_hits, has_pending_hits};
use crate::shown_health::{
    DeathPose, ShownAir, ShownHealth, hide_death, hide_removed_health, show_death,
    show_inserted_health,
};
use crate::spawn_health::give_start_health;

#[derive(Clone, Copy, Debug, Default)]
pub struct HealthRequestPlugin;

impl Plugin for HealthRequestPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<HealthRequest>();
        if !app.is_plugin_added::<HurtTimerCountPlugin>() {
            app.add_plugins(HurtTimerCountPlugin);
        }
        app.add_systems(
            Update,
            apply_health_requests
                .run_if(messages_pending::<HealthRequest>)
                .in_set(DamageSet::FrameRequests),
        );
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct HurtTimerCountPlugin;

impl Plugin for HurtTimerCountPlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) = app.try_register_required_components::<Player, Air>() {
            tracing::error!("a player does not require its air supply: {error}");
        }
        app.init_resource::<TimerWork>();
        app.configure_sets(
            FixedUpdate,
            DamageSet::Count
                .run_if(tick_runs_normally)
                .in_set(GameTickSystems),
        );
        app.configure_sets(
            FixedUpdate,
            (
                DamageSet::PlayerCooldown,
                DamageSet::PlayerCollect,
                DamageSet::PlayerFilter,
                DamageSet::PlayerApply,
                DamageSet::PlayerCount,
            )
                .chain()
                .in_set(DamageSet::PlayerTick),
        );
        app.configure_sets(FixedUpdate, DamageSet::PlayerTick.in_set(GameTickSystems));
        app.add_systems(
            FixedUpdate,
            (
                count_timers
                    .run_if(has_other_timers)
                    .in_set(DamageSet::Count),
                cool_players
                    .run_if(has_player_timers)
                    .in_set(DamageSet::PlayerCooldown),
                count_player_timers
                    .run_if(has_player_timers)
                    .in_set(DamageSet::PlayerCount),
            ),
        );
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DamagePlugin;

impl Plugin for DamagePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameRules>();
        if !app.is_plugin_added::<MobAttributesPlugin>() {
            app.add_plugins(MobAttributesPlugin);
        }
        if !app.is_plugin_added::<MobPlugin>() {
            app.add_plugins(MobPlugin);
        }
        let living: Vec<EntityType> = EntityType::ALL
            .iter()
            .copied()
            .filter(|&kind| LivingKind::of(kind).is_some())
            .collect();
        app.entity_data(&living)
            .entry::<ShownHealth>(index::HEALTH)
            .over::<DeathPose>(index::POSE);
        app.entity_data(&[EntityType::Player])
            .entry::<ShownAir>(index::AIR_SUPPLY);
        app.add_observer(show_inserted_health);
        app.add_observer(hide_removed_health);
        app.add_observer(show_death);
        app.add_observer(hide_death);
        app.add_observer(give_start_health);
        app.init_resource::<GameTime>();
        app.init_resource::<PendingHits>();
        app.init_resource::<CommandHits>();
        app.init_resource::<DamageTypeRules>();
        app.init_resource::<ImmunityTable>();
        app.add_message::<AttributeChanged>();
        app.init_resource::<ClampCursor>();
        if !app.is_plugin_added::<HurtTimerCountPlugin>() {
            app.add_plugins(HurtTimerCountPlugin);
        }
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
                .before(MotionPass),
        );
        app.configure_sets(
            FixedUpdate,
            (
                DamageSet::Collect,
                DamageSet::Filter,
                DamageSet::Apply,
                DamageSet::PlayerTick,
                DamageSet::Report,
            )
                .chain()
                .in_set(TickSet::WorldWrite)
                .after(MotionPass),
        );
        app.configure_sets(
            FixedUpdate,
            (DamageSet::Collect, DamageSet::Filter, DamageSet::Apply).in_set(GameTickSystems),
        );
        app.configure_sets(
            FixedUpdate,
            DamageSet::Requests
                .in_set(TickSet::WorldWrite)
                .after(DamageSet::Report),
        );
        app.configure_sets(FixedUpdate, DamageSet::Clamp.in_set(TickSet::Project));
        add_command_settle(app);
        app.add_systems(
            FixedUpdate,
            (
                (bake_damage_types, bake_immunity)
                    .run_if(resource_exists_and_changed::<CurrentRegistries>)
                    .in_set(TickSet::DomainInput),
                clamp_health
                    .run_if(on_message::<AttributeChanged>)
                    .in_set(DamageSet::Clamp),
                apply_health_requests
                    .run_if(messages_pending::<HealthRequest>)
                    .in_set(DamageSet::PacketRequests),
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
                apply_health_requests
                    .run_if(messages_pending::<HealthRequest>)
                    .in_set(DamageSet::Requests),
                forget_attackers
                    .run_if(any_with_component::<HurtBy>)
                    .after(DamageSet::Requests)
                    .in_set(TickSet::WorldWrite),
            ),
        );
    }
}

fn add_command_settle(app: &mut App) {
    app.configure_sets(
        CommandSettle,
        (
            (DamageSet::PacketFilter, DamageSet::PacketApply).in_set(SettleSet::Hits),
            DamageSet::PacketReport.in_set(SettleSet::Report),
        ),
    );
    app.configure_sets(
        CommandSettle,
        (
            DamageSet::PacketFilter.before(DamageSet::PacketApply),
            DamageSet::Clamp.after(SettleSet::Effects),
        ),
    );
    app.add_systems(
        CommandSettle,
        (
            apply_command_hits
                .run_if(has_command_hits)
                .in_set(DamageSet::PacketApply),
            clamp_health
                .run_if(on_message::<AttributeChanged>)
                .in_set(DamageSet::Clamp),
        ),
    );
}
