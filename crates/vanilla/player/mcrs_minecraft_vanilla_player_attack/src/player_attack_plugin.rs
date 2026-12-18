use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::{
    schedule::IntoScheduleConfigs, schedule::SystemCondition,
    schedule::common_conditions::on_message,
};
use mcrs_minecraft_attack_cooldown::AttackCounter;
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_damage::{DamageSet, Damaged, PendingHits};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_tick::TickSet;

use crate::attack_counter::{
    LastMainHandKind, reset_on_main_hand_change, reset_on_punch, start_counting,
};
use crate::attack_knockback::{AttackKnockbacks, has_attack_knockbacks};
use crate::attack_packet::on_attack;
use crate::attack_particles::{PlayerFallState, track_player_fall};
use crate::knock_back::knock_back;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerAttackPlugin;

impl Plugin for PlayerAttackPlugin {
    fn build(&self, app: &mut App) {
        if let Err(error) = app.try_register_required_components::<Player, AttackCounter>() {
            tracing::error!("a player does not require its attack counter: {error}");
        }
        if let Err(error) = app.try_register_required_components::<Player, LastMainHandKind>() {
            tracing::error!("a player does not require its main-hand tracker: {error}");
        }
        if let Err(error) = app.try_register_required_components::<Player, PlayerFallState>() {
            tracing::error!("a player does not require its fall state: {error}");
        }
        app.init_resource::<PendingHits>()
            .init_resource::<AttackKnockbacks>()
            .add_message::<OutboundPlayerPacket>()
            .add_message::<Damaged>()
            .add_observer(start_counting)
            .add_observer(on_attack)
            .add_observer(reset_on_punch)
            .add_systems(
                FixedUpdate,
                (
                    track_player_fall.in_set(TickSet::Simulate),
                    reset_on_main_hand_change.in_set(TickSet::Project),
                    knock_back
                        .run_if(has_attack_knockbacks.or_else(on_message::<Damaged>))
                        .in_set(DamageSet::PacketReport),
                ),
            );
    }
}
