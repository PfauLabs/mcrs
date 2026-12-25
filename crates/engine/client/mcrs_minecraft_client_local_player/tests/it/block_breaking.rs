use crate::support::session_with;
use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_client_column_cache::{BlockPredictions, ColumnStore};
use mcrs_minecraft_client_fixtures::Server;
use mcrs_minecraft_client_local_player::block_breaking::BlockBreakingPlugin;
use mcrs_minecraft_client_player::PlayerLoad;
use mcrs_minecraft_client_session_fixtures::{FLOOR_TOP, Joined, joined, login, receive};
use mcrs_minecraft_client_world::attack_input::AttackInput;
use mcrs_minecraft_core::Look;
use mcrs_minecraft_engine_entity::{Rotation, Transform as PhysicsTransform};
use mcrs_minecraft_engine_item::HolderCommandsExt;
use mcrs_minecraft_engine_slots::Selected;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_item_stack::{Count, ItemStack};
use mcrs_minecraft_protocol::{Decode, Packet, VarInt};
use mcrs_minecraft_protocol_clientbound::PositionFlags;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerPosition;
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundClientTickEnd, ServerboundPlayerAction,
};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_registry_fixtures::{
    block_state, blocks, item_kind, test_item_table, test_registries,
};
use mcrs_minecraft_volume::BlockVolume;
use mcrs_voxel::BlockPos;
use std::error::Error;

const TARGET: BlockPos = BlockPos::new(8, 15, 10);
const EYE_STAND: DVec3 = DVec3::new(8.5, FLOOR_TOP, 8.5);

fn drain_actions(server: &mut Server, ticks: usize) -> Result<Vec<PlayerAction>, Box<dyn Error>> {
    let mut actions = Vec::new();
    let mut seen_ticks = 0;
    while seen_ticks < ticks {
        let frame = server.next_frame()?;
        if frame.id == ServerboundPlayerAction::ID {
            let packet = ServerboundPlayerAction::decode(&mut &frame.body[..])?;
            actions.push(packet.action);
        } else if frame.id == ServerboundClientTickEnd::ID {
            seen_ticks += 1;
        }
    }
    Ok(actions)
}

fn setup_survival(with_pickaxe: bool) -> Option<(App, Server, Entity, Entity)> {
    let session = session_with(EYE_STAND, BlockBreakingPlugin);
    let player = session.player;
    let Joined {
        mut app,
        server,
        connection,
    } = joined(session.app).ok()?;
    app.insert_resource(blocks().clone());
    app.init_resource::<BlockPredictions>();
    app.insert_resource(test_item_table());
    app.insert_resource(CurrentRegistries::new(test_registries().clone()));
    receive(&mut app, connection, &login(GameMode::Survival).ok()?).ok()?;
    let stone = block_state("minecraft:stone", &[]);
    app.world_mut()
        .resource_mut::<ColumnStore>()
        .set_block(TARGET, stone);
    app.world_mut()
        .get_mut::<PhysicsTransform>(player)?
        .rotation = Rotation::new(0.0, 45.0);
    app.world_mut()
        .entity_mut(player)
        .insert(PlayerLoad::Loaded);
    if with_pickaxe {
        let pickaxe = ItemStack::new(item_kind("minecraft:wooden_pickaxe"), Count::new(1)?);
        app.world_mut().entity_mut(player).insert(Selected(0));
        app.world_mut()
            .commands()
            .entity(player)
            .load_inventory(vec![Some(pickaxe)]);
        app.world_mut().flush();
    }
    for _ in 0..3 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    app.update();
    Some((app, server, connection, player))
}

#[test]
fn cbk_srv_003_wooden_pickaxe_tag_speeds_survival_stone_break() {
    let (mut app, mut server, _connection, _player) =
        setup_survival(true).expect("survival session starts");
    let stone = block_state("minecraft:stone", &[]);
    assert_eq!(
        app.world().resource::<ColumnStore>().block(TARGET).ok(),
        Some(stone)
    );

    *app.world_mut().resource_mut::<AttackInput>() = AttackInput {
        presses: 1,
        down: true,
        ..AttackInput::default()
    };
    app.world_mut().run_schedule(FixedUpdate);

    let mut broke_at = None;
    for tick in 1..30 {
        *app.world_mut().resource_mut::<AttackInput>() = AttackInput {
            presses: 0,
            down: true,
            ..AttackInput::default()
        };
        app.world_mut().run_schedule(FixedUpdate);
        let state = app.world().resource::<ColumnStore>().block(TARGET).ok();
        if state != Some(stone) {
            broke_at = Some(tick);
            break;
        }
    }
    assert_eq!(broke_at, Some(22));

    app.update();
    let actions = drain_actions(&mut server, 26).expect("the client sends its actions");
    assert_eq!(
        actions,
        [
            PlayerAction::StartDestroyBlock,
            PlayerAction::StopDestroyBlock,
        ]
    );

    let (mut bare_app, _bare_server, _bare_conn, _bare_player) =
        setup_survival(false).expect("bare-hand survival session starts");
    *bare_app.world_mut().resource_mut::<AttackInput>() = AttackInput {
        presses: 1,
        down: true,
        ..AttackInput::default()
    };
    bare_app.world_mut().run_schedule(FixedUpdate);
    for _ in 1..23 {
        *bare_app.world_mut().resource_mut::<AttackInput>() = AttackInput {
            presses: 0,
            down: true,
            ..AttackInput::default()
        };
        bare_app.world_mut().run_schedule(FixedUpdate);
    }
    assert_eq!(
        bare_app
            .world()
            .resource::<ColumnStore>()
            .block(TARGET)
            .ok(),
        Some(stone)
    );
}

#[test]
fn cbk_srv_006_position_aborts_survival_break() {
    let (mut app, mut server, connection, _player) =
        setup_survival(false).expect("survival session starts");
    *app.world_mut().resource_mut::<AttackInput>() = AttackInput {
        presses: 1,
        down: true,
        ..AttackInput::default()
    };
    app.world_mut().run_schedule(FixedUpdate);
    for _ in 0..15 {
        *app.world_mut().resource_mut::<AttackInput>() = AttackInput {
            presses: 0,
            down: true,
            ..AttackInput::default()
        };
        app.world_mut().run_schedule(FixedUpdate);
    }

    receive(
        &mut app,
        connection,
        &ClientboundPlayerPosition {
            teleport_id: VarInt(9),
            position: EYE_STAND,
            velocity: DVec3::ZERO,
            look: Look {
                yaw: 0.0,
                pitch: 45.0,
            },
            flags: PositionFlags::default(),
        },
    )
    .expect("player position packet delivers");
    app.world_mut().run_schedule(FixedUpdate);
    app.update();
    assert_eq!(
        drain_actions(&mut server, 20).expect("the client sends its actions"),
        [
            PlayerAction::StartDestroyBlock,
            PlayerAction::AbortDestroyBlock,
            PlayerAction::StartDestroyBlock,
        ]
    );
}
