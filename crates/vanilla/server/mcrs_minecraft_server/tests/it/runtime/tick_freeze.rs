use std::sync::mpsc;

use bevy_app::{App, Last, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{Query, Res, Resource, With};
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_engine_bus::{GameTime, PacketPayload};
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_entity_motion::Contacts;
use mcrs_minecraft_engine_host::{ServerStateHostPlugin, WorldClockHostPlugin};
use mcrs_minecraft_engine_registries::WorldClockPlugin;
use mcrs_minecraft_engine_tick::TickPace;
use mcrs_minecraft_environment::AdvanceTime;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::GameEventKind;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundTickingState, ClientboundTickingStep,
};
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
use mcrs_minecraft_server::VanillaEntityPhysicsPlugin;
use mcrs_minecraft_text::TextContent;
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_server_state::ServerStateCommandsPlugin;
use mcrs_minecraft_wire::{Bounded, VarInt};

use crate::command::commands::queue_stone_column;
use crate::host_app::{self, PlayServer};
use crate::support::chats;

const OPERATOR: Uuid = Uuid::from_u128(1);
const VIEWER: Uuid = Uuid::from_u128(2);

#[derive(Debug, PartialEq)]
enum Ticking {
    State(ClientboundTickingState),
    Step(ClientboundTickingStep),
}

#[derive(Resource, Clone)]
struct PigHeights(mpsc::Sender<f64>);

impl Plugin for PigHeights {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.clone());
        app.add_systems(Last, note_pig_height);
    }
}

fn note_pig_height(pigs: Query<&Transform, With<Contacts>>, heights: Res<PigHeights>) {
    if let Some(pig) = pigs.iter().next() {
        let _ = heights.0.send(pig.translation.y);
    }
}

fn start() -> (PlayServer, mpsc::Receiver<f64>) {
    let mut app = host_app::make_host_app();
    app.insert_resource(TickPace::new(20));
    app.add_plugins(ServerStateHostPlugin);
    app.add_plugins(WorldClockPlugin);
    app.insert_resource(AdvanceTime(true));
    app.add_plugins(WorldClockHostPlugin);
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins(ServerStateCommandsPlugin);
    app.add_plugins(VanillaEntityPhysicsPlugin);
    let (sent, heights) = mpsc::channel();
    app.add_dimension_plugin(PigHeights(sent));
    (PlayServer::start(app, &[(OPERATOR, 4)], 0), heights)
}

fn ticks(server: &mut PlayServer, operator: Entity, count: usize) -> Vec<PacketPayload> {
    let mut packets = Vec::new();
    for _ in 0..count {
        server
            .app
            .world_mut()
            .resource_mut::<TickPace>()
            .begin_tick();
        packets.extend(server.ticks(operator, 1));
    }
    packets
}

fn run(server: &mut PlayServer, operator: Entity, line: &str) -> (Vec<String>, Vec<Ticking>) {
    server.queue(
        operator,
        &ServerboundChatCommand {
            command: Bounded(line),
        },
    );
    let packets = ticks(server, operator, 4);
    let keys = chats(&packets)
        .into_iter()
        .map(|reply| match &crate::support::unwrapped(&reply).content {
            TextContent::Translate { translate, .. } => translate.to_string(),
            other => panic!("{line}: a translated answer: {other:?}"),
        })
        .collect();
    (keys, ticking(packets))
}

fn ticking(packets: Vec<PacketPayload>) -> Vec<Ticking> {
    packets
        .into_iter()
        .filter_map(|packet| match packet {
            PacketPayload::TickingState(state) => Some(Ticking::State(state)),
            PacketPayload::TickingStep(step) => Some(Ticking::Step(step)),
            _ => None,
        })
        .collect()
}

fn snapshot(server: &PlayServer, heights: &mpsc::Receiver<f64>) -> (i64, f64) {
    let game_time = server.app.world().resource::<GameTime>().0;
    let pig = heights.try_iter().last().expect("the pig exists");
    (game_time, pig)
}

#[test]
fn a_frozen_game_stops_time_and_mobs_until_a_step_runs_them() {
    let (mut server, heights) = start();
    queue_stone_column(&server, 0, 0);
    let (operator, _) = server.join(OPERATOR, "op");
    run(&mut server, operator, "summon minecraft:pig 4 100 4");
    ticks(&mut server, operator, 2);

    assert_eq!(
        run(&mut server, operator, "tick step"),
        (vec!["commands.tick.step.fail".to_owned()], vec![])
    );
    assert_eq!(
        run(&mut server, operator, "tick freeze"),
        (
            vec!["commands.tick.status.frozen".to_owned()],
            vec![Ticking::State(ClientboundTickingState {
                tick_rate: 20.0,
                frozen: true,
            })]
        )
    );
    let (_, joined) = server.join(VIEWER, "viewer");
    let loading = joined.iter().position(|packet| {
        matches!(packet, PacketPayload::GameEvent(event)
            if matches!(event.game_event, GameEventKind::LevelChunksLoadStart))
    });
    let state = joined
        .iter()
        .position(|packet| matches!(packet, PacketPayload::TickingState(_)));
    assert!(
        loading.is_some() && loading < state,
        "the ticking state follows the chunk load start: {joined:?}"
    );
    assert_eq!(
        ticking(joined),
        [
            Ticking::State(ClientboundTickingState {
                tick_rate: 20.0,
                frozen: true,
            }),
            Ticking::Step(ClientboundTickingStep { steps: VarInt(0) })
        ],
        "a join receives the frozen state and the steps"
    );
    let frozen = snapshot(&server, &heights);
    ticks(&mut server, operator, 5);
    assert_eq!(
        snapshot(&server, &heights),
        frozen,
        "nothing moves while frozen"
    );

    let (keys, packets) = run(&mut server, operator, "tick step 3");
    assert_eq!(keys, ["commands.tick.step.success"]);
    assert_eq!(
        packets,
        [Ticking::Step(ClientboundTickingStep { steps: VarInt(3) })]
    );
    ticks(&mut server, operator, 4);
    let (game_time, pig) = snapshot(&server, &heights);
    assert_eq!(game_time, frozen.0 + 3, "a step of 3 runs 3 ticks");
    assert!(pig < frozen.1, "the pig falls during the step");

    assert_eq!(
        run(&mut server, operator, "tick step stop").0,
        ["commands.tick.step.stop.fail"]
    );
    assert_eq!(
        run(&mut server, operator, "tick rate 12.345"),
        (
            vec!["commands.tick.rate.success".to_owned()],
            vec![Ticking::State(ClientboundTickingState {
                tick_rate: 12.345,
                frozen: true,
            })]
        )
    );
    assert_eq!(
        run(&mut server, operator, "tick query").0,
        [
            "commands.tick.status.frozen",
            "commands.tick.query.rate.running",
            "commands.tick.query.percentiles"
        ]
    );
    run(&mut server, operator, "tick unfreeze");
    let before = snapshot(&server, &heights).0;
    ticks(&mut server, operator, 2);
    assert_eq!(snapshot(&server, &heights).0, before + 2, "time runs again");
}
