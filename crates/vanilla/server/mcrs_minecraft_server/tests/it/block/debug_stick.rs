use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_player_state::ShiftKey;
use mcrs_minecraft_engine_shared::PlayerOpLevel;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPlayerAction;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_registry_fixtures::test_item_table;
use mcrs_voxel::{BlockPos, BlockStateId};

use super::block_place::{Placer, on_the_ground, placer_in, send, use_on};
use super::block_support::block_at;
use crate::host_app::PlayServer;
use crate::support::{placing_app_with, saved_stack, ticks, write_block};

const UPDATE: &str = "system_chat item.minecraft.debug_stick.update overlay true";
const EMPTY: &str = "system_chat item.minecraft.debug_stick.empty overlay true";

const PLAIN: &str = r#"{id:"minecraft:debug_stick"}"#;
const SHAPE_SELECTED: &str = r#"{id:"minecraft:debug_stick",components:{"minecraft:debug_stick_state":{"minecraft:oak_log":"axis","minecraft:oak_stairs":"shape"}}}"#;

struct Case {
    mode: GameMode,
    level: u8,
    sneak: bool,
    stick: &'static str,
    block: &'static str,
    property: &'static str,
    before: &'static str,
    after: &'static str,
    message: Option<&'static str>,
}

const OAK_LOG: Case = Case {
    mode: GameMode::Creative,
    level: 2,
    sneak: false,
    stick: PLAIN,
    block: "minecraft:oak_log",
    property: "axis",
    before: "x",
    after: "z",
    message: Some(UPDATE),
};

fn stick_user(stick: &str) -> (PlayServer, Placer, BlockPos) {
    let (mut server, user, ground) = placer_in(placing_app_with(test_item_table()), on_the_ground);
    let world = server.world();
    let stack = world.get::<Slots>(user.player).unwrap().get(0).unwrap();
    let stick = saved_stack(&test_item_table(), stick);
    world
        .entity_mut(stack)
        .insert((stick.kind(), stick.as_template().patch().clone()));
    (server, user, ground)
}

#[test]
fn a_click_does_not_put_back_a_block_that_the_cascade_of_a_break_removed() {
    let (mut server, user, ground) = stick_user(PLAIN);
    let world = server.world();
    let dimension = world.get::<InDimension>(user.player).unwrap().0;
    world
        .entity_mut(user.player)
        .insert((PlayerGameMode(GameMode::Creative), PlayerOpLevel(2)));
    let snow = world
        .resource::<Blocks>()
        .default_state("minecraft:snow")
        .unwrap();
    let above = ground.offset(0, 1, 0);
    write_block(&mut server, dimension, above, snow, BlockUpdateFlags::all());
    ticks(&mut server, 2);
    assert_eq!(block_at(&mut server, dimension, above), snow);

    server.queue(
        user.anchor,
        &ServerboundPlayerAction {
            action: PlayerAction::StartDestroyBlock,
            pos: ground,
            direction: Direction::Up,
            sequence: VarInt(1),
        },
    );
    send(&mut server, &user, &use_on(above, Direction::Up, 2));

    assert_eq!(block_at(&mut server, dimension, ground), BlockStateId::AIR);
    assert_eq!(block_at(&mut server, dimension, above), BlockStateId::AIR);
}

#[test]
fn dbg_use_and_prp_two_clicks_of_one_tick_cycle_a_property() {
    for case in [
        OAK_LOG,
        Case {
            sneak: true,
            after: "y",
            ..OAK_LOG
        },
        Case {
            level: 1,
            after: "x",
            message: None,
            ..OAK_LOG
        },
        Case {
            mode: GameMode::Survival,
            level: 4,
            after: "x",
            message: None,
            ..OAK_LOG
        },
        Case {
            block: "minecraft:stone",
            message: Some(EMPTY),
            ..OAK_LOG
        },
        Case {
            block: "minecraft:oak_stairs",
            property: "facing",
            before: "north",
            after: "west",
            ..OAK_LOG
        },
        Case {
            stick: SHAPE_SELECTED,
            block: "minecraft:oak_stairs",
            property: "shape",
            before: "straight",
            after: "inner_right",
            ..OAK_LOG
        },
    ] {
        let name = format!(
            "{:?} level {} sneak {} {} {}",
            case.mode, case.level, case.sneak, case.block, case.property
        );
        let (mut server, user, ground) = stick_user(case.stick);
        let world = server.world();
        let blocks = world.resource::<Blocks>();
        let default = blocks.default_state(case.block).unwrap();
        let block = blocks.owner(default).unwrap();
        let state = |value| {
            block
                .with_text(default, case.property, value)
                .unwrap_or(default)
        };
        let (before, after) = (state(case.before), state(case.after));
        let dimension = world.get::<InDimension>(user.player).unwrap().0;
        world.entity_mut(user.player).insert((
            PlayerGameMode(case.mode),
            PlayerOpLevel(case.level),
            ShiftKey(case.sneak),
        ));
        write_block(
            &mut server,
            dimension,
            ground,
            before,
            BlockUpdateFlags::all(),
        );
        ticks(&mut server, 2);

        server.queue(user.anchor, &use_on(ground, Direction::Up, 1));
        let answer = send(&mut server, &user, &use_on(ground, Direction::Up, 2));

        assert_eq!(block_at(&mut server, dimension, ground), after, "{name}");
        let messages: Vec<&str> = answer
            .placer
            .iter()
            .map(String::as_str)
            .filter(|line| line.starts_with("system_chat"))
            .collect();
        assert_eq!(
            messages,
            vec![case.message; 2]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>(),
            "{name}"
        );
        assert_eq!(
            answer.placer.last().map(String::as_str),
            Some("ack 2"),
            "{name}"
        );
        let watched: Vec<String> = (before != after)
            .then(|| format!("block_update {} {}", ground.y, after.number()))
            .into_iter()
            .collect();
        assert_eq!(answer.watcher, watched, "{name}");
    }
}
