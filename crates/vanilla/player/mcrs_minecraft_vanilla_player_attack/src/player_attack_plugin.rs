use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::schedule::IntoScheduleConfigs;
use mcrs_minecraft_attack_cooldown::AttackCounter;
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_damage::{DamageSet, Damaged, PendingHits};
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_player::PlayerSignal;
use mcrs_minecraft_engine_player_state::{FallDistancePlugin, LastMovePlugin};
use mcrs_minecraft_engine_tick::{BirthClock, TickSet};

use crate::attack_counter::{reset_on_punch, reset_on_swing, start_counting};
use crate::attack_knockback::{AttackKnockbacks, has_attack_knockbacks};
use crate::attack_packet::on_attack;
use crate::held_kind::{LastHeldKind, reset_on_held_change};
use crate::knock_back::knock_back;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerAttackPlugin;

impl Plugin for PlayerAttackPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<FallDistancePlugin>() {
            app.add_plugins(FallDistancePlugin);
        }
        if !app.is_plugin_added::<LastMovePlugin>() {
            app.add_plugins(LastMovePlugin);
        }
        app.init_resource::<GameRules>();
        if let Err(error) = app.try_register_required_components::<Player, AttackCounter>() {
            tracing::error!("a player does not require its attack counter: {error}");
        }
        if let Err(error) = app.try_register_required_components::<Player, LastHeldKind>() {
            tracing::error!("a player does not require its last held item: {error}");
        }
        app.init_resource::<PendingHits>()
            .init_resource::<BirthClock>()
            .init_resource::<AttackKnockbacks>()
            .add_message::<OutboundPlayerPacket>()
            .add_message::<Damaged>()
            .add_message::<PlayerSignal>()
            .add_observer(start_counting)
            .add_observer(on_attack)
            .add_observer(reset_on_punch)
            .add_observer(reset_on_swing)
            .add_systems(
                FixedUpdate,
                (
                    knock_back
                        .run_if(has_attack_knockbacks)
                        .in_set(DamageSet::PacketReport),
                    reset_on_held_change.in_set(TickSet::Project),
                ),
            );
    }
}
