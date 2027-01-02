use std::path::{Path, PathBuf};
use std::sync::mpsc;

use bevy_app::{App, FixedUpdate, Plugin, PluginGroup};
use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::{Schedules, SingleThreadedExecutor};
use bevy_ecs::system::Res;
use bevy_ecs::world::World;
use bevy_math::DVec3;
use bytes::Bytes;
use mcrs_minecraft_client_ticks::{Event, Move, Recording, Teleport};
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_player::VelocitySent;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_serverbound::MoveFlags;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    PlayerCommandAction, PlayerInputFlags, ServerboundAcceptTeleportation,
    ServerboundClientTickEnd, ServerboundMovePlayerPos, ServerboundMovePlayerPosRot,
    ServerboundMovePlayerRot, ServerboundMovePlayerStatusOnly, ServerboundPlayerCommand,
    ServerboundPlayerInput,
};
use mcrs_minecraft_server::MinecraftServerPlugins;
use mcrs_minecraft_vanilla_move_check::{
    Check, Mismatch, MoveCheckPlugin, MovementMismatch, RunPhase, RunSummary,
};
use mcrs_minecraft_wire::VarInt;
use mcrs_test_alloc::{CountingAllocator, allocations};

use crate::command::commands::queue_stone_column;
use crate::host_app::{self, Arrival, PlayServer, pending_teleport};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

const FIXTURES: &str = "../../../rules/entity/mcrs_minecraft_move_predict/tests/fixtures";
const RECORDED_FLOOR: &str = "minecraft:stone";
const RECORDED_FLOOR_TOP: f64 = 100.0;
const FLOOR_TOP: f64 = 64.0;

#[derive(Resource, Clone)]
struct Mismatches(mpsc::Sender<MovementMismatch>);

impl Plugin for Mismatches {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.clone());
        app.add_observer(|mismatch: On<MovementMismatch>, seen: Res<Mismatches>| {
            let _ = seen.0.send(*mismatch);
        });
    }
}

struct Client {
    server: PlayServer,
    anchor: Entity,
    player: Entity,
    shift: DVec3,
    sent: Vec<PacketPayload>,
    mismatches: mpsc::Receiver<MovementMismatch>,
}

impl Client {
    fn join(app: App, recording: &Recording) -> Self {
        Self::arrive(app, recording, PlayServer::load)
    }

    fn arrive(
        mut app: App,
        recording: &Recording,
        before_the_teleport: impl FnOnce(&mut PlayServer, Entity),
    ) -> Self {
        let start = recording
            .events
            .iter()
            .find_map(|event| match event {
                Event::Teleport(teleport) => Some(*teleport),
                _ => None,
            })
            .expect("a recording starts with a teleport");
        let (seen, mismatches) = mpsc::channel();
        app.add_dimension_plugin(Mismatches(seen));
        let mut server = PlayServer::start(app, &[], 0);
        for column_x in -3..=3 {
            for column_z in -3..=3 {
                queue_stone_column(&server, column_x, column_z);
            }
        }
        let shift = DVec3::Y * (FLOOR_TOP - RECORDED_FLOOR_TOP);
        let dim = server.dim;
        let arrival = Arrival {
            uuid: Uuid::from_u128(1),
            name: "player",
            position: DVec3::from_array(start.position) + shift,
            view_distance: 2,
        };
        let anchor = host_app::admit(&mut server.app, dim, &arrival);
        server.ticks(anchor, 3);
        let player = server.seen(anchor).entity;
        crate::support::set_game_mode(&server, player, GameMode::Survival);
        before_the_teleport(&mut server, anchor);
        let mut client = Self {
            server,
            anchor,
            player,
            shift,
            sent: Vec::new(),
            mismatches,
        };
        let (_, pending) = client
            .server
            .ticks_to_player(anchor, 1, |world, player| pending_teleport(world, player));
        client.accept(&start, pending.expect("the join sends a teleport"));
        client
    }

    fn accept(&mut self, teleport: &Teleport, (id, position): (i32, DVec3)) {
        self.server.queue(
            self.anchor,
            &ServerboundAcceptTeleportation {
                teleport_id: VarInt(id),
                position: position.into(),
                look: teleport.rotation,
            },
        );
    }

    fn play(&mut self, recording: &Recording) {
        let start = recording
            .events
            .iter()
            .position(|event| matches!(event, Event::Teleport(_)))
            .expect("a recording starts with a teleport");
        for event in &recording.events[start + 1..] {
            self.apply(event);
        }
    }

    fn apply(&mut self, event: &Event) {
        match event {
            Event::TickEnd => {
                self.server.queue(self.anchor, &ServerboundClientTickEnd);
                self.tick();
            }
            Event::Move(step) => self.report(step),
            Event::Input(keys) => self.server.queue(
                self.anchor,
                &ServerboundPlayerInput {
                    input: PlayerInputFlags::new()
                        .with_forward(keys.forward)
                        .with_backward(keys.backward)
                        .with_left(keys.left)
                        .with_right(keys.right)
                        .with_jump(keys.jump)
                        .with_shift(keys.shift)
                        .with_sprint(keys.sprint),
                },
            ),
            Event::Sprinting(on) => self.server.queue(
                self.anchor,
                &ServerboundPlayerCommand {
                    entity_id: VarInt(0),
                    action: if *on {
                        PlayerCommandAction::StartSprinting
                    } else {
                        PlayerCommandAction::StopSprinting
                    },
                    data: VarInt(0),
                },
            ),
            Event::Motion(velocity) => {
                let sent = VelocitySent {
                    entity: self.player,
                    velocity: DVec3::from_array(*velocity),
                };
                self.server.at_tick_start(move |world| world.trigger(sent));
            }
            _ => {}
        }
    }

    fn report(&mut self, step: &Move) {
        let flags = MoveFlags::new()
            .with_on_ground(step.on_ground)
            .with_horizontal_collision(step.horizontal_collision);
        let position = step
            .position
            .map(|position| (DVec3::from_array(position) + self.shift).into());
        let (server, anchor) = (&mut self.server, self.anchor);
        match (position, step.rotation) {
            (Some(position), Some(look)) => server.queue(
                anchor,
                &ServerboundMovePlayerPosRot {
                    position,
                    look,
                    flags,
                },
            ),
            (Some(position), None) => {
                server.queue(anchor, &ServerboundMovePlayerPos { position, flags });
            }
            (None, Some(look)) => server.queue(anchor, &ServerboundMovePlayerRot { look, flags }),
            (None, None) => server.queue(anchor, &ServerboundMovePlayerStatusOnly { flags }),
        }
    }

    fn tick(&mut self) {
        let packets = self.server.ticks(self.anchor, 1);
        self.sent.extend(packets);
    }

    fn phases(&self) -> Vec<RunPhase> {
        self.mismatches
            .try_iter()
            .map(|mismatch| mismatch.phase)
            .collect()
    }
}

fn observed_app() -> App {
    let mut app = host_app::make_host_app();
    app.add_plugins(MoveCheckPlugin);
    app
}

fn recording(path: &Path) -> Recording {
    std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        .parse()
        .unwrap_or_else(|error| panic!("{}: {error:?}", path.display()))
}

fn recorded(name: &str) -> Recording {
    recording(&Path::new(FIXTURES).join(name))
}

fn phases_of(app: App, recording: &Recording) -> Vec<RunPhase> {
    let mut client = Client::join(app, recording);
    client.play(recording);
    client.phases()
}

fn with_a_step_aside(mut recording: Recording, aside: f64) -> Recording {
    let mut positions: Vec<&mut [f64; 3]> = recording
        .events
        .iter_mut()
        .filter_map(|event| match event {
            Event::Move(step) => step.position.as_mut(),
            _ => None,
        })
        .collect();
    let middle = positions.len() / 2;
    for position in &mut positions[middle..] {
        position[2] += aside;
    }
    recording
}

#[test]
fn a_clean_session_reports_nothing() {
    for name in [
        "conformance/c1_walk.txt",
        "conformance/c1_sprint_jump.txt",
        "conformance/c1_sneak_edge.txt",
        "conformance/c1_fall.txt",
    ] {
        assert_eq!(phases_of(observed_app(), &recorded(name)), [], "{name}");
    }
}

#[test]
fn one_step_aside_reports_one_run_and_sends_the_player_nothing() {
    let recording = with_a_step_aside(recorded("conformance/c1_sprint_jump.txt"), 0.5);
    let mut client = Client::join(observed_app(), &recording);
    client.play(&recording);

    let phases = client.phases();
    let [RunPhase::Started(first), RunPhase::Ended(run)] = phases[..] else {
        panic!("one run has a start and an end: {phases:?}");
    };
    let expected = Mismatch {
        check: Check::Offset,
        ..first
    };
    assert_eq!(first, expected);
    assert!((first.offset - 0.5).abs() < 0.01, "{first:?}");
    let expected = RunSummary {
        largest: first,
        mismatches: 1,
        ..run
    };
    assert_eq!(run, expected);
    let corrections = client
        .sent
        .iter()
        .filter(|packet| {
            matches!(
                packet,
                PacketPayload::PlayerPosition(_) | PacketPayload::Disconnect { .. }
            )
        })
        .count();
    assert_eq!(corrections, 0, "the observer never corrects a player");
}

#[test]
fn a_cheat_reports_a_run() {
    for name in [
        "cheats/fly/c1_jump.txt",
        "cheats/speed/c1_walk.txt",
        "cheats/no_fall/c1_jump.txt",
    ] {
        let phases = phases_of(observed_app(), &recorded(name));
        assert!(
            matches!(phases.first(), Some(RunPhase::Started(_))),
            "{name}: {phases:?}"
        );
    }
}

#[test]
fn a_client_that_hides_a_change_of_its_flags_reports_a_run() {
    let mut recording = recorded("conformance/c1_walk.txt");
    recording.events.retain(|event| match event {
        Event::Move(step) => step.position.is_some() || step.rotation.is_some(),
        _ => true,
    });
    let phases = phases_of(observed_app(), &recording);
    let Some(RunPhase::Started(first)) = phases.first() else {
        panic!("the run has a start: {phases:?}");
    };
    assert_eq!(first.check, Check::OnGround, "{first:?}");
}

#[test]
fn a_tick_of_a_loading_client_is_skipped_when_the_load_ends_in_the_same_server_tick() {
    let recording = recorded("conformance/c1_walk.txt");
    let mut client = Client::arrive(observed_app(), &recording, |_, _| {});
    for _ in 0..3 {
        client
            .server
            .queue(client.anchor, &ServerboundClientTickEnd);
    }
    client.server.load(client.anchor);
    client.play(&recording);
    assert_eq!(client.phases(), []);
}

#[test]
fn a_server_has_no_observer_by_default() {
    let plugins = MinecraftServerPlugins::default().build();
    assert!(!plugins.contains::<MoveCheckPlugin>());
}

#[test]
fn a_steady_tick_of_the_observer_allocates_nothing() {
    let [without, with] = [host_app::make_host_app(), observed_app()].map(steady_allocations);
    assert_eq!(with, without);
}

fn steady_allocations(app: App) -> usize {
    let recording = recorded("conformance/c1_walk.txt");
    let mut client = Client::join(app, &recording);
    client.play(&recording);
    let (_, allocated) = client
        .server
        .ticks_to_player(client.anchor, 1, least_allocations);
    allocated
}

fn least_allocations(world: &mut World, player: Entity) -> usize {
    for (_, schedule) in world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(SingleThreadedExecutor::default());
    }
    (0..20)
        .map(|_| {
            let before = allocations();
            world.trigger(Received::<ServerboundClientTickEnd>::new(
                player,
                Bytes::new(),
            ));
            world.run_schedule(FixedUpdate);
            allocations() - before
        })
        .min()
        .expect("a tick ran")
}

mod exhaustive {
    use super::*;

    fn recordings_of(directory: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                found.extend(recordings_of(&path));
            } else {
                found.push(path);
            }
        }
        found.sort();
        found
    }

    fn is_replayable(recording: &Recording) -> bool {
        let floors = &recording.header.fills;
        let teleports = recording
            .events
            .iter()
            .filter(|event| matches!(event, Event::Teleport(_)))
            .count();
        let changes = recording.events.iter().any(|event| match event {
            Event::Explosion(_)
            | Event::Block(_)
            | Event::ChunkForgotten(_)
            | Event::UseItem
            | Event::RemoveEffect(_) => true,
            Event::Abilities(abilities) => abilities.may_fly,
            Event::Effect(effect) => effect.name != "minecraft:resistance",
            Event::Attribute(attribute) => !attribute.modifiers.is_empty(),
            _ => false,
        });
        floors.len() == 1 && floors[0].state == RECORDED_FLOOR && teleports == 1 && !changes
    }

    #[test]
    fn every_clean_session_on_a_flat_floor_reports_nothing() {
        let mut replayed = 0;
        for path in recordings_of(&Path::new(FIXTURES).join("conformance")) {
            let recording = recording(&path);
            if is_replayable(&recording) {
                replayed += 1;
                assert_eq!(
                    phases_of(observed_app(), &recording),
                    [],
                    "{}",
                    path.display()
                );
            }
        }
        assert!(replayed > 20, "{replayed} sessions were replayed");
    }
}
