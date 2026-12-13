use bevy_app::FixedUpdate;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundSetCarriedItem;
use mcrs_minecraft_wire::Encode;
use mcrs_minecraft_wire::VarInt;
use mcrs_voxel::BlockPos;

use crate::server::click::Packet;
use crate::server::click::claim;
use crate::server::click::click;
use crate::server::click::joined;
use crate::server::creative::send;
use crate::server::fixture::DIRT;
use crate::server::fixture::STONE;
use crate::server::fixture::app;
use crate::server::fixture::dropped;
use crate::server::fixture::holders;
use crate::server::fixture::stacks;

#[test]
fn inventory_inputs_of_one_tick_apply_in_the_order_they_arrive() {
    let mut app = app();
    let world = app.world_mut();
    let player = joined(world);
    world
        .entity_mut(player)
        .insert(PlayerGameMode(GameMode::Creative));
    let mut select = Vec::new();
    ServerboundSetCarriedItem { slot: 1 }
        .encode(&mut select)
        .expect("the packet encodes");
    let mut drop = Vec::new();
    ServerboundPlayerAction {
        action: PlayerAction::DropItem,
        pos: BlockPos::new(0, 0, 0),
        direction: Direction::Down,
        sequence: VarInt(0),
    }
    .encode(&mut drop)
    .expect("the packet encodes");

    world.trigger(Received::<ServerboundSetCarriedItem>::new(
        player,
        select.into(),
    ));
    send(world, player, 37, DIRT, 3);
    world.trigger(Received::<ServerboundPlayerAction>::new(
        player,
        drop.into(),
    ));
    click(
        world,
        player,
        Packet::pick_up(1, 37).claiming(vec![(37, None)], claim(DIRT, 2)),
    );
    world.run_schedule(FixedUpdate);

    let cursor = holders(world, player).cursor;
    assert_eq!(stacks(world, player), [(0, STONE, 5)]);
    assert_eq!(stacks(world, cursor), [(0, DIRT, 2)]);
    assert_eq!(dropped(world), [(DIRT, 1, 40)]);
}
