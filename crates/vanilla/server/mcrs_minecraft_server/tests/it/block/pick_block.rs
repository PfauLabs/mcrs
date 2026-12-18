use bevy_ecs::entity::Entity;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_engine_block_update::BlockSetRequest;
use mcrs_minecraft_engine_bus::{PacketPayload, PacketTarget};
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_registries::install_item_table;
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPickItemFromBlock;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_registry_fixtures::test_item_table;
use mcrs_minecraft_server::{
    VanillaBlockPlacePlugin, VanillaEntityPhysicsPlugin, VanillaItemEntityPlugin,
};
use mcrs_voxel::BlockPos;

use super::block_place::{Placer, on_the_ground, placer_in};
use crate::host_app::{self, PlayServer};
use crate::support::{Out, ticks};

const STONE: u16 = 1;

fn picker() -> (PlayServer, Placer, BlockPos) {
    let mut app = host_app::make_host_app();
    install_item_table(app.world_mut(), test_item_table()).unwrap();
    app.add_plugins((
        VanillaEntityPhysicsPlugin,
        VanillaItemEntityPlugin,
        VanillaBlockPlacePlugin,
    ));
    placer_in(app, on_the_ground)
}

fn hotbar(server: &mut PlayServer, player: Entity) -> (u8, Vec<Option<u16>>) {
    let world = server.world();
    let selected = world.get::<Selected>(player).unwrap().0;
    let slots = world.get::<Slots>(player).unwrap();
    let kinds = (0..9)
        .map(|slot| slots.get(slot))
        .collect::<Vec<_>>()
        .into_iter()
        .map(|stack| stack.map(|stack| world.get::<Kind>(stack).unwrap().0))
        .collect();
    (selected, kinds)
}

fn pick(server: &mut PlayServer, placer: &Placer, pos: BlockPos) -> Vec<i32> {
    server.queue(
        placer.anchor,
        &ServerboundPickItemFromBlock {
            pos,
            include_data: false,
        },
    );
    ticks(server, 3)
        .iter()
        .filter_map(|out| match out {
            Out::Packet(packet)
                if matches!(packet.target, PacketTarget::SinglePlayer(target) if target == placer.session) =>
            {
                match &packet.data {
                    PacketPayload::SetHeldSlot(held) => Some(held.slot.0),
                    _ => None,
                }
            }
            _ => None,
        })
        .collect()
}

fn replace_ground(server: &mut PlayServer, placer: &Placer, pos: BlockPos, block: &str) {
    let world = server.world();
    let dimension = world.get::<InDimension>(placer.player).unwrap().0;
    let new_state = world
        .resource::<Blocks>()
        .default_state(&format!("minecraft:{block}"))
        .unwrap();
    world
        .resource_mut::<bevy_ecs::message::Messages<BlockSetRequest>>()
        .write(BlockSetRequest {
            dimension,
            pos,
            new_state,
            flags: BlockUpdateFlags::all(),
            recursion_left: 1,
        });
    ticks(server, 2);
}

#[test]
fn pck_inv_003_a_held_item_is_selected_and_the_held_slot_is_sent_also_when_it_did_not_change() {
    let (mut server, placer, ground) = picker();
    let held = pick(&mut server, &placer, ground);

    assert_eq!(held, [0]);
    let (selected, kinds) = hotbar(&mut server, placer.player);
    assert_eq!(
        (selected, kinds.first().copied().flatten()),
        (0, Some(STONE))
    );
}

#[test]
fn pck_inv_004_a_creative_pick_of_a_new_item_takes_the_next_empty_hotbar_slot() {
    let (mut server, placer, ground) = picker();
    replace_ground(&mut server, &placer, ground, "dirt");

    let held = pick(&mut server, &placer, ground);

    assert_eq!(held, [1]);
    let (selected, kinds) = hotbar(&mut server, placer.player);
    assert_eq!(selected, 1);
    assert_eq!(kinds.first().copied().flatten(), Some(STONE));
    assert!(
        kinds
            .get(1)
            .copied()
            .flatten()
            .is_some_and(|kind| kind != STONE)
    );
}

#[test]
fn pck_blk_001_a_block_out_of_range_gets_no_result() {
    let (mut server, placer, ground) = picker();
    replace_ground(&mut server, &placer, ground, "dirt");
    let far = BlockPos::new(ground.x + 40, ground.y, ground.z);

    assert!(pick(&mut server, &placer, far).is_empty());
    assert_eq!(hotbar(&mut server, placer.player).0, 0);
}

#[test]
fn pck_chk_001_a_spectator_gets_no_result() {
    let (mut server, placer, ground) = picker();
    replace_ground(&mut server, &placer, ground, "dirt");
    server
        .world()
        .get_mut::<PlayerGameMode>(placer.player)
        .unwrap()
        .0 = GameMode::Spectator;

    assert!(pick(&mut server, &placer, ground).is_empty());
    let (selected, kinds) = hotbar(&mut server, placer.player);
    assert_eq!((selected, kinds.get(1).copied().flatten()), (0, None));
}
