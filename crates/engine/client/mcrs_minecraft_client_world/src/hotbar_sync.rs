use bevy::prelude::*;
use mcrs_minecraft_client_connection::ClientConnection;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_inventory_input::InventoryClientSet;
use mcrs_minecraft_item::LAST_HOTBAR_SLOT;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::WritePacket;
use mcrs_minecraft_protocol_clientbound::clientbound::{ClientboundLogin, ClientboundSetHeldSlot};
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundSetCarriedItem;

use mcrs_minecraft_client_player::LocalPlayerTick;
use mcrs_minecraft_client_session::Player;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct SendSelectedSlot;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LastSentHotbarSlot(pub(crate) u8);

pub struct HotbarSyncPlugin;

impl Plugin for HotbarSyncPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<Player, LastSentHotbarSlot>()
            .add_observer(on_login)
            .add_observer(on_set_held_slot)
            .add_systems(
                FixedUpdate,
                send_selected_slot
                    .in_set(SendSelectedSlot)
                    .before(LocalPlayerTick)
                    .before(InventoryClientSet::Predict)
                    .run_if(any_with_component::<ClientConnection>),
            );
    }
}

fn on_login(
    event: On<Received<ClientboundLogin>>,
    mut player: Query<(&mut Selected, &mut LastSentHotbarSlot), With<Player>>,
) {
    if event.packet().is_none() {
        return;
    }
    if let Ok((mut selected, mut last_sent)) = player.single_mut() {
        selected.set_if_neq(Selected(0));
        last_sent.set_if_neq(LastSentHotbarSlot(0));
    }
}

fn on_set_held_slot(
    event: On<Received<ClientboundSetHeldSlot>>,
    mut player: Query<&mut Selected, With<Player>>,
) {
    let Some(packet) = event.packet() else {
        return;
    };
    let Some(slot) = u8::try_from(packet.slot.0)
        .ok()
        .filter(|slot| *slot <= LAST_HOTBAR_SLOT)
    else {
        return;
    };
    if let Ok(mut selected) = player.single_mut() {
        selected.set_if_neq(Selected(slot));
    }
}

fn send_selected_slot(
    player: Single<(&Selected, &mut LastSentHotbarSlot), With<Player>>,
    connection: Single<(&mut ClientConnection, &ConnectionState)>,
) {
    let (mut connection, state) = connection.into_inner();
    if *state != ConnectionState::Game {
        return;
    }
    let (selected, mut last_sent) = player.into_inner();
    if selected.0 == last_sent.0 {
        return;
    }
    connection.write_packet(&ServerboundSetCarriedItem {
        slot: u16::from(selected.0),
    });
    last_sent.set_if_neq(LastSentHotbarSlot(selected.0));
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::DVec3;
    use mcrs_minecraft_client_player::{ClientPlayerPlugin, GameModePlugin, player_at};
    use mcrs_minecraft_client_session_fixtures::{TestSession, login};
    use mcrs_minecraft_game_mode::GameMode;
    use mcrs_minecraft_protocol::VarInt;

    fn slots(session: &TestSession) -> (u8, u8) {
        let world = session.app.world();
        (
            world.get::<Selected>(session.player).unwrap().0,
            world.get::<LastSentHotbarSlot>(session.player).unwrap().0,
        )
    }

    #[test]
    fn set_held_slot_selects_a_hotbar_slot_and_a_login_resets_both_slots() {
        let mut session = TestSession::new(
            (GameModePlugin, ClientPlayerPlugin, HotbarSyncPlugin),
            player_at(DVec3::ZERO, 0.0, 0.0),
        );
        session.receive(login(GameMode::Survival).unwrap()).unwrap();
        for (value, selected) in [(4, 4), (9, 4), (-1, 4), (100, 4), (8, 8), (0, 0), (6, 6)] {
            session
                .receive(ClientboundSetHeldSlot {
                    slot: VarInt(value),
                })
                .unwrap();
            assert_eq!(slots(&session), (selected, 0), "set_held_slot {value}");
        }
        session
            .app
            .world_mut()
            .entity_mut(session.player)
            .insert(LastSentHotbarSlot(6));
        session.receive(login(GameMode::Survival).unwrap()).unwrap();
        assert_eq!(slots(&session), (0, 0), "after a login");
    }
}
