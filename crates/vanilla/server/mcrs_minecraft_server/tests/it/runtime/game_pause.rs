use std::sync::mpsc;

use bevy_app::{App, Last, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use bevy_ecs::world::World;
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
use mcrs_minecraft_engine_bus::{ColumnChange, GameTime, PacketPayload};
use mcrs_minecraft_engine_cells::{AutosaveCadence, AutosavePlugin};
use mcrs_minecraft_engine_channel::ToDim;
use mcrs_minecraft_engine_dimension::{AddDimensionPlugins, Dimension};
use mcrs_minecraft_engine_entity_motion::Contacts;
use mcrs_minecraft_engine_host::{
    GamePauseHostPlugin, ServerStateHostPlugin, WorldClockHostPlugin,
};
use mcrs_minecraft_engine_item::Dropped;
use mcrs_minecraft_engine_registries::WorldClockPlugin;
use mcrs_minecraft_engine_shared::InboundPlayerDespawn;
use mcrs_minecraft_engine_tick::{GamePause, PauseWish};
use mcrs_minecraft_environment::AdvanceTime;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_server::{VanillaEntityPhysicsPlugin, VanillaItemEntityPlugin};
use mcrs_minecraft_text::TextContent;
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_wire::Bounded;
use mcrs_voxel::{BlockPos, BlockStateId};

use crate::command::commands::queue_stone_column;
use crate::host_app::{self, PlayServer};
use crate::support::{WATCHER, chats, hears, set_host, stone_items};
use crate::world::persistence::block_at;

const OPERATOR: Uuid = Uuid::from_u128(1);
const FILLED: BlockPos = BlockPos::new(1, 100, 1);

fn start() -> (PlayServer, mpsc::Receiver<PacketPayload>) {
    let mut app = host_app::make_host_app();
    app.insert_resource(stone_items());
    app.add_plugins(ServerStateHostPlugin);
    app.add_plugins(WorldClockPlugin);
    app.insert_resource(AdvanceTime(true));
    app.add_plugins(WorldClockHostPlugin);
    app.add_plugins(AutosavePlugin);
    app.add_plugins(GamePauseHostPlugin);
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins(VanillaEntityPhysicsPlugin);
    app.add_plugins(VanillaItemEntityPlugin);
    let (captured, changes) = mpsc::channel();
    app.add_dimension_plugin_to(OVERWORLD, CapturesChanges(captured));
    (PlayServer::start(app, &[(OPERATOR, 4)], 0), changes)
}

fn command(server: &mut PlayServer, operator: Entity, line: &str) -> Vec<PacketPayload> {
    server.queue(
        operator,
        &ServerboundChatCommand {
            command: Bounded(line),
        },
    );
    server.ticks(operator, 2)
}

fn replies(packets: &[PacketPayload]) -> Vec<String> {
    chats(packets)
        .into_iter()
        .map(|reply| match &reply.content {
            TextContent::Translate { translate, .. } => translate.to_string(),
            other => panic!("a translated answer: {other:?}"),
        })
        .collect()
}

#[derive(Resource, Clone)]
struct CapturesChanges(mpsc::Sender<PacketPayload>);

impl Plugin for CapturesChanges {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.clone());
        app.add_systems(Last, capture);
    }
}

fn capture(mut changes: MessageReader<ColumnChange>, captured: Res<CapturesChanges>) {
    for change in changes.read().filter(|change| hears(WATCHER, change)) {
        let _ = captured.0.send(change.payload.clone());
    }
}

fn changes_filled(changes: &mpsc::Receiver<PacketPayload>) -> bool {
    let changes: Vec<PacketPayload> = changes.try_iter().collect();
    changes.iter().any(|payload| match payload {
        PacketPayload::BlockUpdate(update) => update.block_pos == FILLED,
        PacketPayload::SectionBlocksUpdate(_) => true,
        _ => false,
    })
}

#[derive(Debug, PartialEq)]
struct Snapshot {
    game_time: i64,
    pig: f64,
    item: f64,
}

fn snapshot(server: &PlayServer, (pig, item): (f64, f64)) -> Snapshot {
    let game_time = server.app.world().resource::<GameTime>().0;
    Snapshot {
        game_time,
        pig,
        item,
    }
}

fn fallen(world: &mut World) -> (f64, f64) {
    let pig = world
        .query_filtered::<&Transform, With<Contacts>>()
        .iter(world)
        .map(|transform| transform.translation.y)
        .next()
        .expect("the pig exists");
    let item = world
        .query_filtered::<&Transform, With<Dropped>>()
        .iter(world)
        .map(|transform| transform.translation.y)
        .next()
        .expect("the item exists");
    (pig, item)
}

fn filled_block(world: &mut World) -> Option<BlockStateId> {
    let dimension = world
        .query_filtered::<Entity, With<Dimension>>()
        .single(world)
        .expect("one dimension");
    block_at(world, dimension, FILLED)
}

#[test]
fn menu_pause_011_a_paused_local_world_keeps_commands_and_stops_the_game_tick() {
    let (mut server, changes) = start();
    queue_stone_column(&server, 0, 0);
    let (operator, _) = server.join(OPERATOR, "op");
    command(&mut server, operator, "summon minecraft:pig 4 100 4");
    command(
        &mut server,
        operator,
        "summon minecraft:item 6 100 6 {Item:{id:\"minecraft:stone\",count:1}}",
    );
    let (_, fell) = server.ticks_to(operator, 2, fallen);

    let before = snapshot(&server, fell);
    set_host(&mut server, PauseWish::Pause);
    let (_, fell) = server.ticks_to(operator, 1, fallen);
    assert_eq!(
        snapshot(&server, fell),
        before,
        "the first paused tick runs no game tick"
    );
    assert_eq!(
        *server.app.world().resource::<GamePause>(),
        GamePause::Starting
    );
    assert!(
        server.app.world().resource::<AutosaveCadence>().is_due(),
        "a pause saves at its start"
    );
    let paused = snapshot(&server, fell);
    let (_, fell) = server.ticks_to(operator, 5, fallen);
    assert_eq!(
        snapshot(&server, fell),
        paused,
        "nothing advances in a pause"
    );

    let (packets, filled) = server.send_to(
        operator,
        &ServerboundChatCommand {
            command: Bounded("fill 1 100 1 1 100 1 minecraft:stone"),
        },
        filled_block,
    );
    assert_eq!(replies(&packets), ["commands.fill.success"]);
    let stone = filled.expect("the filled section is loaded");
    assert_ne!(stone, BlockStateId::AIR, "the command writes in a pause");
    assert!(
        !changes_filled(&changes),
        "the block update waits for the end of the pause"
    );

    set_host(&mut server, PauseWish::Run);
    let (resumed, filled) = server.ticks_to(operator, 1, filled_block);
    let set_time = resumed
        .iter()
        .find_map(|packet| match packet {
            PacketPayload::SetTime(set_time) => Some(set_time.game_time),
            _ => None,
        })
        .expect("the first tick after a pause sends the time");
    assert_eq!(set_time, paused.game_time);
    assert!(changes_filled(&changes), "the held block update goes out");
    assert_eq!(filled, Some(stone));
    let (_, fell) = server.ticks_to(operator, 2, fallen);
    let running = snapshot(&server, fell);
    assert!(running.game_time > paused.game_time, "time advances again");
    assert!(running.pig < paused.pig, "the pig falls again");
    assert!(running.item < paused.item, "the item falls again");
}

fn pause_and_save(server: &mut PlayServer) -> (GamePause, bool) {
    let world = server.app.world();
    (
        *world.resource::<GamePause>(),
        world.resource::<AutosaveCadence>().is_due(),
    )
}

#[test]
fn menu_pause_011_a_pause_needs_the_host_to_start_and_outlasts_its_leave() {
    let (mut server, _) = start();
    queue_stone_column(&server, 0, 0);
    set_host(&mut server, PauseWish::Pause);
    let before_login: Vec<_> = (0..3)
        .map(|_| {
            server.ticks_all(1);
            pause_and_save(&mut server)
        })
        .collect();
    assert_eq!(
        before_login,
        [(GamePause::Running, false); 3],
        "a pause wish before the host joins starts no pause and no save"
    );

    let (operator, _) = server.join(OPERATOR, "op");
    assert!(
        server.app.world().resource::<GamePause>().is_paused(),
        "the wish pauses the world once the host is in play"
    );
    let paused = server.app.world().resource::<GameTime>().0;

    let session = server.session_of(operator).expect("the host has a session");
    let dim = server.dim;
    server.submit_to(dim, ToDim::Despawn(InboundPlayerDespawn { session }));
    server.ticks_all(4);
    assert_eq!(
        server.seen_in(dim, operator).map(|seen| seen.entity),
        None,
        "the host has left"
    );
    assert_eq!(
        (
            *server.app.world().resource::<GamePause>(),
            server.app.world().resource::<GameTime>().0,
        ),
        (GamePause::Paused, paused),
        "the pause outlasts the leave of the host"
    );
}
