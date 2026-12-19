use crate::answer_suggestion::answer_suggestion;
use crate::command_event::CommandEvent;
use crate::command_limits::CommandLimits;
use crate::command_queue::{CommandQueue, LinePacket, QueuedLine};
use crate::executor::{Deferred, DimExecutor, has_health, settle};
use crate::parse_line::{
    CheckedLine, LineToParse, ParseSource, ParsedLine, PlayerRun, parse_line, wall_clock_message,
};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::With;
use bevy_ecs::query::QueryState;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use bevy_ecs::world::{Mut, World};
use mcrs_command::{End, Limits, Resume, SourceLists, Stage};
use mcrs_minecraft_command_context::{
    CommandFailure, CommandSet, CommandTargets, DimensionEntry, Handler, PlayerEntry,
    RunningCommand,
};
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, system_message};
use mcrs_minecraft_engine_channel::{
    CommandCompleted, CommandEnd, CommandHandoff, DimMail, ForeignPlayers, SourceState,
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
}

impl Run<'_> {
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
        let checked = match parsed {
            Ok(checked) => checked,
            Err(error) => {
                tracing::error!("a command line did not parse: {error}");
                None
            }
        };
        let Some(CheckedLine {
            source,
            signed_stages,
        }) = checked
        else {
            return (line, None);
        };
        let player_run = match signed_stages {
            None => None,
            Some(stages) => match self.world.run_system_cached(wall_clock_message) {
                Ok(message) => Some(PlayerRun { message, stages }),
                Err(error) => {
                    tracing::error!("a signed command line has no wall clock: {error}");
                    let failure = system_message(player, &CommandFailure::failed().text());
                    if let Some(mut messages) = self
                        .world
                        .get_resource_mut::<Messages<OutboundPlayerPacket>>()
                    {
                        messages.write_batch(failure);
                    }
                    return (line, None);
                }
            },
        };
        (line, Some(ParsedLine { source, player_run }))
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
        let (line, parsed) = self.parse::<S>(player, line, ParseSource::Player, packet);
        let Some(ParsedLine { source, player_run }) = parsed else {
            self.complete(player, CommandEnd::Unparsed, 0, 0);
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
            self.complete(player, CommandEnd::Cancelled, 0, 0);
            return event.line;
        }
        let CommandEvent { source, line, .. } = event;
        let start = Resume {
            stage: 0,
            sources: vec![source.clone()],
            cost: 0,
        };
        self.chain(player, line, source, start, player_run)
    }

    fn handoff<S: CommandSet>(&mut self, handoff: CommandHandoff) {
        let CommandHandoff {
            output,
            line,
            origin,
            stage,
            sources,
            cost,
            ..
        } = handoff;
        let (line, parsed) = self.parse::<S>(
            output,
            line,
            ParseSource::Given(origin),
            LinePacket::Command,
        );
        let Some(ParsedLine { source: origin, .. }) = parsed else {
            self.complete(output, CommandEnd::Unparsed, 0, 0);
            return;
        };
        let start = Resume {
            stage,
            sources,
            cost,
        };
        self.chain(output, line, origin, start, None);
    }

    fn chain(
        &mut self,
        output: PlayerSession,
        line: String,
        origin: SourceState,
        start: Resume<SourceState>,
        player_run: Option<PlayerRun>,
    ) -> String {
        let Some(mut running) = self.world.get_resource_mut::<RunningCommand>() else {
            self.complete(output, CommandEnd::Ran(End::Failed), 0, 0);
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
            output,
            player_run,
            deferred: self.deferred,
            successes: 0,
        };
        let end = mcrs_command::resume(self.stages, start, self.limits, &mut executor, self.lists);
        let successes = executor.successes;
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
        self.hand_off(output, &line, &origin, first, spent);
        self.complete(output, CommandEnd::Ran(end), successes, handoffs);
        line
    }

    fn complete(
        &mut self,
        output: PlayerSession,
        end: CommandEnd,
        successes: u32,
        handoffs: usize,
    ) {
        self.world
            .get_resource_or_init::<DimMail>()
            .complete(CommandCompleted {
                output,
                end,
                successes,
                handoffs,
            });
    }

    fn hand_off(
        &mut self,
        output: PlayerSession,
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
                    output,
                    line: line.to_owned(),
                    origin: origin.clone(),
                    stage,
                    sources,
                    cost,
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
