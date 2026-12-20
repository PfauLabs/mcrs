use crate::answer_suggestion::answer_suggestion;
use crate::command_event::CommandEvent;
use crate::command_limits::CommandLimits;
use crate::command_queue::{CommandQueue, LinePacket, QueuedLine};
use crate::executor::{Deferred, DimExecutor, has_health, settle};
use crate::parse_line::{LineToParse, ParseSource, ParsedLine, parse_line};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::With;
use bevy_ecs::query::QueryState;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use bevy_ecs::world::{Mut, World};
use mcrs_command::{End, Limits, Resume, SourceLists, Stage};
use mcrs_minecraft_command_context::{
    CommandSet, CommandTargets, DimensionEntry, Handler, PlayerEntry,
    RunningCommand,
};
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_engine_channel::{
    CommandHandoff, DimMail, ForeignPlayers, LineEnded, LineId, PlayerRun, SourceState,
};
use mcrs_minecraft_engine_damage::Health;
use mcrs_minecraft_engine_dimension::DimensionLabel;
use mcrs_minecraft_engine_dimension::RunningDimensions;
use mcrs_minecraft_engine_entity::{Player, Transform};
use mcrs_minecraft_engine_player_flow::DepartureRequests;
use mcrs_minecraft_engine_player_state::PlayerBody;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_game_mode::PlayerGameMode;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_resource_id::Id;

#[derive(Resource, Default)]
pub(crate) struct PassBuffers {
    stages: Vec<Stage<Handler>>,
    lists: SourceLists<SourceState>,
    queue: CommandQueue,
    deferred: Vec<Deferred>,
    players: Option<QueryState<PlayerRow, With<Player>>>,
    dimension_entries: Vec<DimensionEntry>,
    player_entries: Vec<PlayerEntry>,
    next_line: u64,
}

type PlayerRow = (
    Entity,
    &'static Owner,
    &'static GameProfile,
    &'static Transform,
    &'static PlayerGameMode,
    PlayerBody,
    Option<&'static Health>,
);

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
pub(crate) fn commands_pending(
    queue: Res<CommandQueue>,
    handoffs: Option<Res<Messages<CommandHandoff>>>,
) -> bool {
    !queue.is_empty() || handoffs.is_some_and(|handoffs| !handoffs.is_empty())
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::exclusive_system,
        reason = "command handlers run as systems against the whole dimension world"
    )
)]
pub(crate) fn run_commands<S: CommandSet>(world: &mut World) {
    world.try_resource_scope(|world, mut buffers: Mut<PassBuffers>| {
        let Some(here) = world.get_resource::<DimensionLabel>().map(|label| label.0) else {
            return;
        };
        let buffers = &mut *buffers;
        let limits = world
            .get_resource::<CommandLimits>()
            .copied()
            .unwrap_or_default()
            .0;
        if let Some(mut received) = world.get_resource_mut::<CommandQueue>() {
            std::mem::swap(&mut *received, &mut buffers.queue);
        }
        let handoffs: Vec<CommandHandoff> = world
            .get_resource_mut::<Messages<CommandHandoff>>()
            .map(|mut handoffs| handoffs.drain().collect())
            .unwrap_or_default();
        collect_targets(world, buffers, here);
        let mut run = Run {
            world,
            here,
            limits,
            stages: &mut buffers.stages,
            lists: &mut buffers.lists,
            deferred: &mut buffers.deferred,
            next_line: &mut buffers.next_line,
        };
        for handoff in handoffs {
            run.handoff::<S>(handoff);
        }
        for queued in buffers.queue.lines.drain(..) {
            let line = run.line::<S>(queued);
            if line.capacity() > 0 {
                buffers.queue.spare.push(line);
            }
        }
        for queued in buffers.queue.suggestions.drain(..) {
            let answered = run
                .world
                .run_system_cached_with(answer_suggestion::<S>, &queued);
            if let Err(error) = answered {
                tracing::error!("a suggestion request was not answered: {error}");
            }
            settle(run.world);
        }
        if let Some(mut received) = world.get_resource_mut::<CommandQueue>() {
            received.spare.append(&mut buffers.queue.spare);
            received
                .spare_arguments
                .append(&mut buffers.queue.spare_arguments);
        }
    });
}

struct Run<'a> {
    world: &'a mut World,
    here: Entity,
    limits: Limits,
    stages: &'a mut Vec<Stage<Handler>>,
    lists: &'a mut SourceLists<SourceState>,
    deferred: &'a mut Vec<Deferred>,
    next_line: &'a mut u64,
}

#[derive(Clone, Copy)]
struct LineRun {
    id: LineId,
    output: PlayerSession,
    player_run: Option<PlayerRun>,
}

impl Run<'_> {
    fn open_line(&mut self) -> LineId {
        let serial = *self.next_line;
        *self.next_line = serial.wrapping_add(1);
        LineId {
            dim: self.here,
            serial,
        }
    }

    fn parse<S: CommandSet>(
        &mut self,
        player: PlayerSession,
        line: String,
        source: ParseSource,
        packet: LinePacket,
    ) -> (String, Option<ParsedLine>) {
        let chain = self
            .world
            .get_resource_mut::<RunningCommand>()
            .map(|mut running| std::mem::take(&mut running.chain))
            .unwrap_or_default();
        let mut input = LineToParse {
            player,
            line,
            source,
            packet,
            chain,
        };
        let parsed = self
            .world
            .run_system_cached_with(parse_line::<S>, &mut input);
        let LineToParse { line, chain, .. } = input;
        if let Some(mut running) = self.world.get_resource_mut::<RunningCommand>() {
            running.chain = chain;
        }
        settle(self.world);
        match parsed {
            Ok(parsed) => (line, parsed),
            Err(error) => {
                tracing::error!("a command line did not parse: {error}");
                (line, None)
            }
        }
    }

    fn line<S: CommandSet>(&mut self, queued: QueuedLine) -> String {
        let QueuedLine {
            player,
            line,
            packet,
        } = queued;
        let entity = self
            .world
            .get_resource::<CommandTargets>()
            .and_then(|targets| targets.players.get(player))
            .and_then(|entry| entry.entity);
        let Some(entity) = entity else {
            return line;
        };
        let id = self.open_line();
        let (line, parsed) = self.parse::<S>(player, line, ParseSource::Player, packet);
        let Some(ParsedLine { source, player_run }) = parsed else {
            self.end_line(id, player, 0);
            return line;
        };
        let mut event = CommandEvent {
            player: entity,
            source,
            line,
            cancelled: false,
        };
        self.world.trigger_ref(&mut event);
        settle(self.world);
        if event.cancelled {
            self.end_line(id, player, 0);
            return event.line;
        }
        let CommandEvent { source, line, .. } = event;
        let start = Resume {
            stage: 0,
            sources: vec![source.clone()],
            cost: 0,
        };
        let run = LineRun {
            id,
            output: player,
            player_run,
        };
        self.chain(run, line, source, start)
    }

    fn handoff<S: CommandSet>(&mut self, handoff: CommandHandoff) {
        let CommandHandoff {
            output,
            line,
            origin,
            stage,
            sources,
            cost,
            player_run,
            line_id,
            ..
        } = handoff;
        let id = line_id.unwrap_or_else(|| self.open_line());
        let (line, parsed) = self.parse::<S>(
            output,
            line,
            ParseSource::Given(origin),
            LinePacket::Command,
        );
        let Some(ParsedLine { source: origin, .. }) = parsed else {
            self.end_line(id, output, 0);
            return;
        };
        let start = Resume {
            stage,
            sources,
            cost,
        };
        let run = LineRun {
            id,
            output,
            player_run,
        };
        self.chain(run, line, origin, start);
    }

    fn chain(
        &mut self,
        run: LineRun,
        line: String,
        origin: SourceState,
        start: Resume<SourceState>,
    ) -> String {
        let Some(mut running) = self.world.get_resource_mut::<RunningCommand>() else {
            self.end_line(run.id, run.output, 0);
            return line;
        };
        if running.line != line {
            running.line = line;
        }
        self.stages.clear();
        self.stages.extend_from_slice(running.chain.stages());
        self.deferred.clear();
        let first = start.stage;
        let spent = start.cost;
        let mut executor = DimExecutor {
            world: self.world,
            here: self.here,
            output: run.output,
            player_run: run.player_run,
            deferred: self.deferred,
        };
        let end = mcrs_command::resume(self.stages, start, self.limits, &mut executor, self.lists);
        if end == End::SequenceLimit {
            tracing::info!(
                "a command stopped at the limit of {} stages and runs",
                self.limits.sequence.max(1)
            );
        }
        let line = self
            .world
            .get_resource_mut::<RunningCommand>()
            .map(|mut running| std::mem::take(&mut running.line))
            .unwrap_or_default();
        let handoffs = self.deferred.len();
        self.hand_off(run, &line, &origin, first, spent);
        self.end_line(run.id, run.output, handoffs);
        line
    }

    fn end_line(&mut self, line: LineId, output: PlayerSession, handoffs: usize) {
        self.world
            .get_resource_or_init::<DimMail>()
            .end_line(LineEnded {
                line,
                output,
                handoffs,
            });
    }

    fn hand_off(
        &mut self,
        run: LineRun,
        line: &str,
        origin: &SourceState,
        first: usize,
        spent: usize,
    ) {
        let last = self.stages.len().saturating_sub(1);
        let budget = self.limits.sequence.max(1);
        for Deferred { to, stage, sources } in self.deferred.drain(..) {
            let cost = if stage == last {
                budget.saturating_sub(sources.len())
            } else {
                let modifiers = self.stages.get(first..stage).map_or(0, |before| {
                    before
                        .iter()
                        .filter(|stage| stage.modifier.is_some())
                        .count()
                });
                spent.saturating_add(modifiers)
            };
            self.world
                .get_resource_or_init::<DimMail>()
                .hand_off(CommandHandoff {
                    to,
                    output: run.output,
                    line: line.to_owned(),
                    origin: origin.clone(),
                    stage,
                    sources,
                    cost,
                    player_run: run.player_run,
                    line_id: Some(run.id),
                });
        }
    }
}

fn collect_targets(world: &mut World, buffers: &mut PassBuffers, here: Entity) {
    let Some(mut targets) = world.remove_resource::<CommandTargets>() else {
        return;
    };
    collect_dimensions(world, &mut buffers.dimension_entries);
    let dimensions = &buffers.dimension_entries;
    let index_of = |label| dimensions.iter().position(|entry| entry.label == label);
    let own = index_of(here);
    let players = buffers
        .players
        .get_or_insert_with(|| world.query_filtered::<PlayerRow, With<Player>>());
    let requests = world.get_resource::<DepartureRequests>();
    buffers.player_entries.clear();
    for (entity, &Owner(session), profile, transform, mode, body, health) in players.iter(world) {
        let dimension = requests
            .and_then(|requests| requests.destination(entity))
            .and_then(|key| dimensions.iter().position(|entry| entry.key == *key))
            .or(own);
        let Some(dimension) = dimension else {
            continue;
        };
        buffers.player_entries.push(PlayerEntry {
            session,
            dimension,
            entity: Some(entity),
            uuid: profile.id,
            name: profile.username.clone(),
            transform: *transform,
            mode: mode.0,
            dimensions: body.dimensions(),
            has_health: has_health(health),
        });
    }
    if let Some(foreign) = world.get_resource::<ForeignPlayers>() {
        for row in foreign.rows() {
            let Some(dimension) = index_of(row.dim) else {
                continue;
            };
            buffers.player_entries.push(PlayerEntry {
                session: row.session,
                dimension,
                entity: None,
                uuid: row.uuid,
                name: row.name.clone(),
                transform: row.transform,
                mode: row.mode,
                dimensions: row.dimensions,
                has_health: row.has_health,
            });
        }
    }
    targets
        .dimensions
        .rebuild(buffers.dimension_entries.drain(..));
    targets.players.rebuild(buffers.player_entries.drain(..));
    world.insert_resource(targets);
}

fn collect_dimensions(world: &World, entries: &mut Vec<DimensionEntry>) {
    entries.clear();
    let (Some(running), Some(types)) = (
        world.get_resource::<RunningDimensions>(),
        world
            .get_resource::<CurrentRegistries>()
            .and_then(|registries| registries.registry::<DimensionTypeFile>()),
    ) else {
        return;
    };
    entries.extend(running.iter().filter_map(|dimension| {
        let id = Id::checked(dimension.dimension_type.number(), types.len())?;
        Some(DimensionEntry {
            label: dimension.label,
            key: dimension.key.clone(),
            coordinate_scale: types.get(id)?.coordinate_scale,
        })
    }));
}
