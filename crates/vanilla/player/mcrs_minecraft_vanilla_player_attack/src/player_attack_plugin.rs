use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::With;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::system::{Query, Res};
use mcrs_minecraft_attack_cooldown::AttackCounter;
use mcrs_minecraft_body_grid::BodyGridRequest;
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_damage::{DamageSet, Damaged, PendingHits};
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_entity_motion_state::{BodyRequest, MotionPass};
use mcrs_minecraft_engine_player::PlayerSignal;
use mcrs_minecraft_engine_player_swing::SwingPlayer;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_tick::{BirthClock, TickSet};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;

use crate::attack_counter::{reset_on_punch, reset_on_swing, start_counting};
use crate::attack_knockback::{AttackKnockbacks, has_attack_knockbacks};
use crate::attack_packet::on_attack;
use crate::held_kind::{LastHeldKind, reset_on_held_change};
use crate::knock_back::knock_back;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerAttackPlugin;

impl Plugin for PlayerAttackPlugin {
    fn build(&self, app: &mut App) {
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
            .add_message::<BodyRequest>()
            .add_message::<PlayerSignal>()
            .add_message::<SwingPlayer>()
            .add_observer(start_counting)
            .add_observer(on_attack)
            .add_observer(reset_on_punch)
            .add_systems(
                FixedUpdate,
                (
                    request_body_grid
                        .run_if(players_can_attack)
                        .in_set(TickSet::Simulate)
                        .before(MotionPass),
                    knock_back
                        .run_if(has_attack_knockbacks)
                        .in_set(DamageSet::PacketReport),
                    (
                        reset_on_swing.run_if(on_message::<SwingPlayer>),
                        reset_on_held_change,
                    )
                        .chain()
                        .in_set(TickSet::Project),
                ),
            );
    }
}

fn players_can_attack(
    rules: Option<Res<GameRules>>,
    players: Query<(), (With<Player>, With<Owner>)>,
) -> bool {
    rules.is_none_or(|rules| rules.is_on(GameRule::Pvp)) && players.iter().nth(1).is_some()
}

fn request_body_grid(mut requests: MessageWriter<BodyGridRequest>) {
    requests.write(BodyGridRequest);
}
