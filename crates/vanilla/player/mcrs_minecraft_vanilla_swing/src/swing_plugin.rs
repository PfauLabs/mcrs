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
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::{ServerboundPlayerAction, ServerboundPunch};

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
        let selected = selected.copied().unwrap_or_default();
        let view = slots
            .and_then(|slots| slots.selected(selected))
            .and_then(|stack| self.stacks.view(stack));
        if source == SwingSource::Stab {
            let _: PiercingWeapon = view.as_ref()?.get()?;
        }
        let animation: Option<AttackAnimation> = view.and_then(|view| view.get());
        Some(SwingPlayer::animated(
            player,
            source,
            Hand::Main,
            animation.map(|animation| animation.0).unwrap_or_default(),
        ))
    }
}
