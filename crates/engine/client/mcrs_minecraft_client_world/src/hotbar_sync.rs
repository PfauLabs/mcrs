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

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ApplySelectedSlot;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LastSentHotbarSlot(pub(crate) u8);

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectSlot {
    Slot(u8),
    Scroll(i32),
}

pub struct HotbarSyncPlugin;

impl Plugin for HotbarSyncPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<Player, LastSentHotbarSlot>()
            .add_message::<SelectSlot>()
            .add_observer(on_login)
            .add_observer(on_set_held_slot)
            .add_systems(
                RunFixedMainLoop,
                select_slot
                    .in_set(ApplySelectedSlot)
                    .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop)
                    .run_if(on_message::<SelectSlot>),
            )
            .add_systems(
                FixedUpdate,
                select_slot
                    .in_set(ApplySelectedSlot)
                    .before(SendSelectedSlot)
                    .run_if(on_message::<SelectSlot>),
            )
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
    mut player: Query<&mut LastSentHotbarSlot, With<Player>>,
    mut requests: MessageWriter<SelectSlot>,
) {
    if event.packet().is_none() {
        return;
    }
    if let Ok(mut last_sent) = player.single_mut() {
        requests.write(SelectSlot::Slot(0));
        last_sent.set_if_neq(LastSentHotbarSlot(0));
    }
}

fn on_set_held_slot(
    event: On<Received<ClientboundSetHeldSlot>>,
    player: Query<(), With<Player>>,
    mut requests: MessageWriter<SelectSlot>,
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
    if player.single().is_ok() {
        requests.write(SelectSlot::Slot(slot));
    }
}

fn select_slot(
    mut requests: ResMut<Messages<SelectSlot>>,
    mut player: Query<&mut Selected, With<Player>>,
) {
    let Ok(mut selected) = player.single_mut() else {
        requests.clear();
        return;
    };
    let slot = requests
        .drain()
        .fold(selected.0, |slot, request| match request {
            SelectSlot::Slot(wanted) if wanted <= LAST_HOTBAR_SLOT => wanted,
            SelectSlot::Slot(_) => slot,
            SelectSlot::Scroll(notches) => slot_after(slot, notches),
        });
    selected.set_if_neq(Selected(slot));
}

fn slot_after(slot: u8, notches: i32) -> u8 {
    match notches.signum() {
        1 => slot.checked_sub(1).unwrap_or(LAST_HOTBAR_SLOT),
        -1 if slot < LAST_HOTBAR_SLOT => slot + 1,
        -1 => 0,
        _ => slot,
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
            session
                .app
                .world_mut()
                .run_system_cached(select_slot)
                .unwrap();
            assert_eq!(slots(&session), (selected, 0), "set_held_slot {value}");
        }
        session
            .app
            .world_mut()
            .entity_mut(session.player)
            .insert(LastSentHotbarSlot(6));
        session.receive(login(GameMode::Survival).unwrap()).unwrap();
        session
            .app
            .world_mut()
            .run_system_cached(select_slot)
            .unwrap();
        assert_eq!(slots(&session), (0, 0), "after a login");
    }

    #[test]
    fn each_notch_moves_the_slot_by_one_and_wraps_at_the_ends() {
        for (slot, wheel, after) in [
            (3, 1, 2),
            (3, -1, 4),
            (0, 1, 8),
            (8, -1, 0),
            (5, 3, 4),
            (5, 0, 5),
        ] {
            assert_eq!(slot_after(slot, wheel), after, "slot {slot}, wheel {wheel}");
        }
    }
}
