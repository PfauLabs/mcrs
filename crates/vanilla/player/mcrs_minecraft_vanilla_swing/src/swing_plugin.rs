use bevy_app::{App, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::query::{With, Without};
use bevy_ecs::system::{Commands, Query, SystemParam};
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_player_state::UnloadedClient;
use mcrs_minecraft_engine_player_swing::{SwingPlayer, SwingSource};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_field::SwingAnimationKind;
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::{ServerboundPlayerAction, ServerboundPunch};
use mcrs_minecraft_swing::{SwingAnimation, SwingKind};

use crate::AttackAnimation;
use mcrs_minecraft_item_equipment::PiercingWeapon;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SwingPlugin;

impl Plugin for SwingPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(on_punch).add_observer(on_player_action);
    }
}

fn on_punch(received: On<Received<ServerboundPunch>>, hands: MainHands, mut commands: Commands) {
    if received.packet().is_some()
        && let Some(swing) = hands.swing(received.entity, SwingSource::Punch)
    {
        commands.trigger(swing);
    }
}

fn on_player_action(
    received: On<Received<ServerboundPlayerAction>>,
    hands: MainHands,
    mut commands: Commands,
) {
    if (received.packet()).is_some_and(|packet| packet.action == PlayerAction::Stab)
        && let Some(swing) = hands.swing(received.entity, SwingSource::Stab)
    {
        commands.trigger(swing);
    }
}

fn protocol_kind(kind: SwingKind) -> SwingAnimationKind {
    match kind {
        SwingKind::None => SwingAnimationKind::None,
        SwingKind::Whack => SwingAnimationKind::Whack,
        SwingKind::Stab => SwingAnimationKind::Stab,
    }
}

fn swing_for_animation(
    player: Entity,
    source: SwingSource,
    animation: Option<SwingAnimation>,
) -> SwingPlayer {
    match animation {
        Some(animation) => SwingPlayer::new(
            player,
            source,
            Hand::Main,
            protocol_kind(animation.kind),
            animation.duration.max(0),
        ),
        None => SwingPlayer::default_main(player, source),
    }
}

type LoadedPlayers<'w, 's> = Query<
    'w,
    's,
    (Option<&'static Slots>, Option<&'static Selected>),
    (With<Owner>, Without<UnloadedClient>),
>;

#[derive(SystemParam)]
struct MainHands<'w, 's> {
    players: LoadedPlayers<'w, 's>,
    stacks: Stacks<'w, 's>,
}

impl MainHands<'_, '_> {
    fn swing(&self, player: Entity, source: SwingSource) -> Option<SwingPlayer> {
        let (slots, selected) = self.players.get(player).ok()?;
        let slot = selected.map_or(0, |selected| selected.0);
        let view = slots
            .and_then(|slots| slots.get(usize::from(slot)))
            .and_then(|stack| self.stacks.view(stack));
        if source == SwingSource::Stab {
            let _: PiercingWeapon = view.as_ref()?.get()?;
        }
        let animation: Option<AttackAnimation> = view.and_then(|view| view.get());
        Some(swing_for_animation(
            player,
            source,
            animation.map(|animation| animation.0),
        ))
    }
}
