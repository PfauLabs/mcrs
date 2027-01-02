use crate::support::session_with;
use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_client_fixtures::Server;
use mcrs_minecraft_client_session_fixtures::{Joined, joined, login, receive};
use mcrs_minecraft_client_world::hotbar_sync::HotbarSyncPlugin;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetHeldSlot;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundClientTickEnd, ServerboundSetCarriedItem,
};
use mcrs_minecraft_wire::{Decode, VarInt};

fn carried_items(server: &mut Server, ticks: usize) -> Option<Vec<Vec<u16>>> {
    let mut sent = vec![Vec::new()];
    while sent.len() <= ticks {
        let frame = server.next_frame().ok()?;
        if frame.id == ServerboundSetCarriedItem::ID {
            let packet = ServerboundSetCarriedItem::decode(&mut &frame.body[..]).ok()?;
            sent.last_mut()?.push(packet.slot);
        } else if frame.id == ServerboundClientTickEnd::ID {
            sent.push(Vec::new());
        }
    }
    sent.pop();
    Some(sent)
}

#[test]
fn a_slot_from_the_server_goes_back_once() {
    let session = session_with(DVec3::ZERO, HotbarSyncPlugin);
    let Joined {
        mut app,
        mut server,
        connection,
    } = joined(session.app).unwrap();
    receive(&mut app, connection, &login(GameMode::Survival).unwrap()).unwrap();
    receive(
        &mut app,
        connection,
        &ClientboundSetHeldSlot { slot: VarInt(4) },
    )
    .unwrap();
    app.world_mut().run_schedule(RunFixedMainLoop);
    for _ in 0..2 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    app.update();
    assert_eq!(carried_items(&mut server, 2).unwrap(), [vec![4], vec![]]);
}
