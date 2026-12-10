use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_client_fixtures::Server;
use mcrs_minecraft_client_local_player::local_player_plugin::LocalPlayerPlugin;
use mcrs_minecraft_client_player::{ClientPlayerPlugin, FoodLevel, GameModePlugin, player_at};
use mcrs_minecraft_client_session_fixtures::{
    Joined, TestSession, joined, login, receive, stone_floor,
};
use mcrs_minecraft_client_world::client_world_plugin::ClientWorldPlugin;
use mcrs_minecraft_client_world::hotbar_sync::HotbarSyncPlugin;
use mcrs_minecraft_damage::Vitals;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::{Decode, Packet, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetHeldSlot;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundClientTickEnd, ServerboundSetCarriedItem,
};

fn carried_items(server: &mut Server, ticks: usize) -> Vec<Vec<u16>> {
    let mut sent = vec![Vec::new()];
    while sent.len() <= ticks {
        let frame = server.next_frame().unwrap();
        if frame.id == ServerboundSetCarriedItem::ID {
            let packet = ServerboundSetCarriedItem::decode(&mut &frame.body[..]).unwrap();
            sent.last_mut().unwrap().push(packet.slot);
        } else if frame.id == ServerboundClientTickEnd::ID {
            sent.push(Vec::new());
        }
    }
    sent.pop();
    sent
}

#[test]
fn a_slot_from_the_server_goes_back_once() {
    let mut session = TestSession::new(
        (
            GameModePlugin,
            ClientPlayerPlugin,
            LocalPlayerPlugin,
            ClientWorldPlugin,
            HotbarSyncPlugin,
        ),
        (
            player_at(DVec3::ZERO, 0.0, 0.0),
            Vitals::new(20.0),
            FoodLevel {
                food: 20,
                saturation: 5.0,
            },
        ),
    );
    stone_floor(&mut session.app);
    let Joined {
        mut app,
        mut server,
        connection,
    } = joined(session.app).unwrap();
    receive(&mut app, connection, login(GameMode::Survival).unwrap()).unwrap();
    receive(
        &mut app,
        connection,
        ClientboundSetHeldSlot { slot: VarInt(4) },
    )
    .unwrap();
    for _ in 0..2 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    app.update();
    assert_eq!(carried_items(&mut server, 2), [vec![4], vec![]]);
}
