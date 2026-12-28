use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::query::{With, Without};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::schedule::common_conditions::{any_with_component, on_message};
use mcrs_minecraft_engine_damage::DamageSet;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_motion_state::MotionPass;
use mcrs_minecraft_engine_health::{Dying, HealthSet, RespawnRequest};
use mcrs_minecraft_engine_shared::PlayerEnteredWorld;
use mcrs_minecraft_engine_tick::{
    CommandSettle, GameTickSystems, SettleSet, TickSet, tick_runs_normally,
};
use mcrs_minecraft_mob_effect::ActiveEffects;

use crate::apply_effect_edits::apply_effect_edits;
use crate::clear_effects::{clear_removed_player_effects, clear_respawned_player_effects};
use crate::effect_changed::EffectChanged;
use crate::effect_edit::EffectEdit;
use crate::send_effect_packets::{send_effect_packets, send_entered_effects};
use crate::tick_effects::tick_effects;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MobEffectSet {
    Write,
    Project,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MobEffectPlugin;

impl Plugin for MobEffectPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<EffectEdit>();
        app.add_message::<EffectChanged>();
        app.add_message::<RespawnRequest>();
        app.add_message::<PlayerEnteredWorld>();
        app.configure_sets(
            FixedUpdate,
            HealthSet::PlayerTick
                .in_set(TickSet::WorldWrite)
                .in_set(GameTickSystems),
        );
        app.add_systems(
            FixedUpdate,
            (
                tick_effects::<Without<Player>>
                    .run_if(tick_runs_normally)
                    .run_if(any_with_component::<ActiveEffects>)
                    .in_set(TickSet::Simulate)
                    .in_set(GameTickSystems)
                    .after(MotionPass),
                (
                    tick_effects::<(With<Player>, Without<Dying>)>,
                    clear_removed_player_effects,
                )
                    .run_if(any_with_component::<ActiveEffects>)
                    .in_set(HealthSet::PlayerTick)
                    .after(HealthSet::PlayerCount),
                (
                    clear_respawned_player_effects.run_if(on_message::<RespawnRequest>),
                    apply_effect_edits.run_if(on_message::<EffectEdit>),
                )
                    .chain()
                    .in_set(MobEffectSet::Write)
                    .in_set(TickSet::WorldWrite)
                    .before(DamageSet::Collect),
                (
                    send_entered_effects.run_if(on_message::<PlayerEnteredWorld>),
                    send_effect_packets.run_if(on_message::<EffectChanged>),
                )
                    .chain()
                    .in_set(MobEffectSet::Project)
                    .in_set(TickSet::Project),
            ),
        );
        app.add_systems(
            CommandSettle,
            apply_effect_edits
                .run_if(on_message::<EffectEdit>)
                .in_set(SettleSet::Effects),
        );
    }
}
