use bevy_app::App;
use bevy_app::FixedUpdate;
use bevy_app::Plugin;
use bevy_app::Update;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::on_message;
use mcrs_minecraft_damage::Air;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_data::EntityDataAppExt;
use mcrs_minecraft_engine_entity_motion_state::MotionPass;
use mcrs_minecraft_engine_mob_attributes::{AttributeChanged, MobAttributesPlugin};
use mcrs_minecraft_engine_tick::{
    CommandSettle, GameTickSystems, SettleSet, TickSet, messages_pending, tick_runs_normally,
};
use mcrs_minecraft_entity_kind::LivingKind;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_protocol_field::entity_data_index as index;

use crate::count_timers::{
    cool_players, count_player_timers, count_timers, has_other_timers, has_player_timers,
};
use crate::health_request::{ClampCursor, apply_health_requests, clamp_health};
use crate::revived::{fill_air, fill_health};
use crate::shown_health::{
    DeathPose, ShownAir, ShownHealth, hide_death, hide_removed_health, show_death,
    show_inserted_health,
};
use crate::spawn_health::give_start_health;
use crate::timer_work::TimerWork;
use crate::{Died, HealthRequest, HealthSet, RespawnRequest};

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
                .in_set(HealthSet::FrameRequests),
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
        app.add_observer(fill_air);
        app.init_resource::<TimerWork>();
        app.configure_sets(
            FixedUpdate,
            HealthSet::Count
                .run_if(tick_runs_normally)
                .in_set(GameTickSystems),
        );
        app.configure_sets(
            FixedUpdate,
            (HealthSet::PlayerCooldown, HealthSet::PlayerCount)
                .chain()
                .in_set(HealthSet::PlayerTick),
        );
        app.configure_sets(FixedUpdate, HealthSet::PlayerTick.in_set(GameTickSystems));
        app.add_systems(
            FixedUpdate,
            (
                count_timers
                    .run_if(has_other_timers)
                    .in_set(HealthSet::Count),
                cool_players
                    .run_if(has_player_timers)
                    .in_set(HealthSet::PlayerCooldown),
                count_player_timers
                    .run_if(has_player_timers)
                    .in_set(HealthSet::PlayerCount),
            ),
        );
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct HealthPlugin;

impl Plugin for HealthPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<MobAttributesPlugin>() {
            app.add_plugins(MobAttributesPlugin);
        }
        if !app.is_plugin_added::<HurtTimerCountPlugin>() {
            app.add_plugins(HurtTimerCountPlugin);
        }
        add_shown_health(app);
        app.add_observer(give_start_health);
        app.add_observer(fill_health);
        app.init_resource::<ClampCursor>();
        app.add_message::<AttributeChanged>();
        app.add_message::<Died>();
        app.add_message::<HealthRequest>();
        app.add_message::<RespawnRequest>();
        app.configure_sets(
            FixedUpdate,
            (
                HealthSet::PacketRequests.in_set(TickSet::ClientInput),
                HealthSet::Count
                    .after(TickSet::ClientInput)
                    .before(TickSet::Simulate)
                    .before(MotionPass),
            ),
        );
        app.configure_sets(
            FixedUpdate,
            (HealthSet::PlayerTick, HealthSet::Requests)
                .chain()
                .in_set(TickSet::WorldWrite)
                .after(MotionPass),
        );
        app.configure_sets(FixedUpdate, HealthSet::Clamp.in_set(TickSet::Project));
        app.configure_sets(CommandSettle, HealthSet::Clamp.after(SettleSet::Effects));
        app.add_systems(
            FixedUpdate,
            (
                clamp_health
                    .run_if(on_message::<AttributeChanged>)
                    .in_set(HealthSet::Clamp),
                apply_health_requests
                    .run_if(messages_pending::<HealthRequest>)
                    .in_set(HealthSet::PacketRequests),
                apply_health_requests
                    .run_if(messages_pending::<HealthRequest>)
                    .in_set(HealthSet::Requests),
            ),
        );
        app.add_systems(
            CommandSettle,
            clamp_health
                .run_if(on_message::<AttributeChanged>)
                .in_set(HealthSet::Clamp),
        );
    }
}

fn add_shown_health(app: &mut App) {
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
}
