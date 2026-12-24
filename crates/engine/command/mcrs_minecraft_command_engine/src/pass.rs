use crate::answer_suggestion::{
    OpenRequest, SuggestionRun, answer_suggestion, continue_suggestion,
};
use crate::command_event::CommandEvent;
use crate::command_limits::CommandLimits;
use crate::command_queue::{CommandQueue, QueuedLine};
use crate::executor::{Deferred, DimExecutor, ResumeWhen, has_health, settle};
use crate::parse_line::{LineToParse, ParseSource, ParsedLine, parse_line};
use crate::player_source::player_level;
use crate::waiting::{
    LaterLines, MAX_LATER_LINES, OpenLine, Waiting, WaitingStage, can_continue, failure_packet,
    real_time,
};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::With;
use bevy_ecs::query::QueryState;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use bevy_ecs::world::{Mut, World};
use mcrs_command::{Chain, End, Limits, Resume, SourceLists, Stage};
use mcrs_minecraft_command_context::{
    CommandSet, CommandTargets, CurrentLoads, DimensionEntry, Handler, PlayerEntry,
};
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_engine_channel::{
    CommandHandoff, CommandWaits, DimMail, ForeignPlayers, SourceState,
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
    chain: Chain<Handler>,
    suggestion: SuggestionRun,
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
    waits: Res<CommandWaits>,
) -> bool {
    !waits.is_idle() || !queue.is_empty() || handoffs.is_some_and(|handoffs| !handoffs.is_empty())
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::exclusive_system,
        reason = "command handlers run as systems against the whole dimension world"
    )
)]
pub(crate) fn run_commands<S: CommandSet>(world: &mut World) {
    let is_ready = world
        .get_resource::<CommandWaits>()
        .is_some_and(CommandWaits::is_ready);
    if is_ready || has_new_work(world) {
        world.try_resource_scope(|world, mut buffers: Mut<PassBuffers>| {
            run_pass::<S>(world, &mut buffers);
        });
    }
    let waiting = world.get_resource::<Waiting>();
    let waits = if waiting.is_none_or(Waiting::is_empty) {
        CommandWaits::Idle
    } else if can_continue(world) {
        CommandWaits::Ready
    } else {
        CommandWaits::Open
    };
    if let Some(mut shown) = world.get_resource_mut::<CommandWaits>() {
        shown.set_if_neq(waits);
    }
}

fn has_new_work(world: &World) -> bool {
    let queue = world.get_resource::<CommandQueue>();
    let handoffs = world.get_resource::<Messages<CommandHandoff>>();
    queue.is_some_and(|queue| !queue.is_empty())
        || handoffs.is_some_and(|handoffs| !handoffs.is_empty())
}

fn run_pass<S: CommandSet>(world: &mut World, buffers: &mut PassBuffers) {
    let Some(here) = world.get_resource::<DimensionLabel>().map(|label| label.0) else {
        return;
    };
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
        parsed: &mut buffers.chain,
        spare: &mut buffers.queue.spare,
    };
    run.continue_lines::<S>();
    for handoff in handoffs {
        run.handoff::<S>(handoff);
    }
    for queued in buffers.queue.lines.drain(..) {
        run.line::<S>(queued);
    }
    let now = real_time(world);
    let waiting = world.get_resource_mut::<Waiting>();
    let requests = waiting.map(|mut waiting| std::mem::take(&mut waiting.requests));
    let mut requests = requests.unwrap_or_default();
    for queued in &buffers.queue.suggestions {
        requests.retain(|open| open.player != queued.player);
    }
    let mut waits: Vec<OpenRequest> = requests
        .into_iter()
        .filter_map(|open| continue_suggestion::<S>(world, open, now, &mut buffers.suggestion))
        .collect();
    for queued in buffers.queue.suggestions.drain(..) {
        waits.retain(|open| open.player != queued.player);
        waits.extend(answer_suggestion::<S>(
            world,
            queued,
            now,
            &mut buffers.suggestion,
        ));
    }
    if let Some(mut waiting) = world.get_resource_mut::<Waiting>() {
        waiting.requests = waits;
    }
    if let Some(mut received) = world.get_resource_mut::<CommandQueue>() {
        received.spare.append(&mut buffers.queue.spare);
    }
}

struct Run<'a> {
    world: &'a mut World,
    here: Entity,
    limits: Limits,
    stages: &'a mut Vec<Stage<Handler>>,
    lists: &'a mut SourceLists<SourceState>,
    deferred: &'a mut Vec<Deferred>,
    parsed: &'a mut Chain<Handler>,
    spare: &'a mut Vec<String>,
}

impl Run<'_> {
    fn parse<S: CommandSet>(
        &mut self,
        player: PlayerSession,
        line: String,
        source: ParseSource,
    ) -> (String, Option<ParsedLine>) {
        let mut input = LineToParse {
            player,
            line,
            source,
            chain: std::mem::take(self.parsed),
        };
        let parsed = parse_line::<S>(self.world, &mut input);
        let LineToParse { line, chain, .. } = input;
        *self.parsed = chain;
        settle(self.world);
        (line, parsed)
    }

    fn recycle(&mut self, line: String) {
        if line.capacity() > 0 {
            self.spare.push(line);
        }
    }

    fn fail(&mut self, player: PlayerSession) {
        if let Some(packet) = failure_packet(player) {
            self.world.write_message(packet);
        }
    }

    fn continue_lines<S: CommandSet>(&mut self) {
        let Some(mut waiting) = self.world.get_resource_mut::<Waiting>() else {
            return;
        };
        let lines = std::mem::take(&mut waiting.lines);
        for open in lines {
            self.continue_line::<S>(open);
        }
        let Some(mut waiting) = self.world.get_resource_mut::<Waiting>() else {
            return;
        };
        for later in std::mem::take(&mut waiting.later) {
            self.line::<S>(later);
        }
    }

    fn continue_line<S: CommandSet>(&mut self, mut open: OpenLine) {
        let ended: Vec<WaitingStage> = open
            .stages
            .extract_if(.., |stage| stage.wait.is_over(self.world))
            .collect();
        if ended.is_empty() {
            self.keep(open);
            return;
        }
        let mut starts: Vec<_> = ended.into_iter().map(|stage| stage.start).collect();
        if open.output != PlayerSession::SERVER {
            let Some(level) = player_level(self.world, open.output) else {
                self.fail(open.output);
                return;
            };
            let old = std::mem::replace(&mut open.origin.level, level);
            if level != old {
                let waiting = open.stages.iter_mut().map(|stage| &mut stage.start);
                let sources = waiting
                    .chain(&mut starts)
                    .flat_map(|start| &mut start.sources);
                sources
                    .filter(|source| source.level == old)
                    .for_each(|source| source.level = level);
                let source = ParseSource::Given(open.origin.clone());
                let (line, parsed) = self.parse::<S>(open.output, open.line, source);
                open.line = line;
                if parsed.is_none() {
                    open.stages.clear();
                    self.keep(open);
                    return;
                }
                std::mem::swap(&mut open.chain, self.parsed);
            }
        }
        for start in starts {
            self.run(&mut open, start);
        }
        self.keep(open);
    }

    fn line<S: CommandSet>(&mut self, queued: QueuedLine) {
        let player = queued.player;
        if let Some(mut waiting) = self.world.get_resource_mut::<Waiting>()
            && waiting.holds(player)
        {
            if waiting.later_lines_of(player) < MAX_LATER_LINES {
                waiting.later.push(queued);
            } else {
                self.recycle(queued.line);
                self.fail(player);
            }
            return;
        }
        let number = CurrentLoads::number_caller(self.world);
        let QueuedLine { line, packet, .. } = queued;
        let entity = self
            .world
            .get_resource::<CommandTargets>()
            .and_then(|targets| targets.players.get(player))
            .and_then(|entry| entry.entity);
        let Some(entity) = entity else {
            return self.recycle(line);
        };
        let (line, parsed) = self.parse::<S>(player, line, ParseSource::Player(packet));
        let Some(ParsedLine { source, player_run }) = parsed else {
            return self.recycle(line);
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
            return self.recycle(event.line);
        }
        let CommandEvent { source, line, .. } = event;
        let start = Resume {
            stage: 0,
            sources: vec![source.clone()],
            cost: 0,
        };
        let mut open = OpenLine {
            output: player,
            player_run,
            later_lines: LaterLines::Wait,
            number,
            line,
            origin: source,
            chain: std::mem::take(self.parsed),
            stages: Vec::new(),
        };
        self.run(&mut open, start);
        self.keep(open);
    }

    fn handoff<S: CommandSet>(&mut self, handoff: CommandHandoff) {
        let number = CurrentLoads::number_caller(self.world);
        let CommandHandoff {
            output,
            line,
            origin,
            stage,
            sources,
            cost,
            player_run,
            ..
        } = handoff;
        let (line, parsed) = self.parse::<S>(output, line, ParseSource::Given(origin));
        let Some(ParsedLine { source: origin, .. }) = parsed else {
            return;
        };
        let start = Resume {
            stage,
            sources,
            cost,
        };
        let mut open = OpenLine {
            output,
            player_run,
            later_lines: LaterLines::Run,
            number,
            line,
            origin,
            chain: std::mem::take(self.parsed),
            stages: Vec::new(),
        };
        self.run(&mut open, start);
        self.keep(open);
    }

    fn keep(&mut self, open: OpenLine) {
        if open.stages.is_empty() {
            *self.parsed = open.chain;
            if open.later_lines == LaterLines::Wait {
                self.recycle(open.line);
            }
        } else if let Some(mut waiting) = self.world.get_resource_mut::<Waiting>() {
            waiting.lines.push(open);
        }
    }

    fn run(&mut self, open: &mut OpenLine, start: Resume<SourceState>) {
        self.stages.clear();
        self.stages.extend_from_slice(open.chain.stages());
        self.deferred.clear();
        let first = start.stage;
        let spent = start.cost;
        let mut executor = DimExecutor {
            world: self.world,
            here: self.here,
            output: open.output,
            player_run: open.player_run,
            number: open.number,
            line: &open.line,
            chain: &open.chain,
            deferred: self.deferred,
        };
        let end = mcrs_command::resume(self.stages, start, self.limits, &mut executor, self.lists);
        if end == End::SequenceLimit {
            tracing::info!(
                "a command stopped at the limit of {} stages and runs",
                self.limits.sequence.max(1)
            );
        }
        self.hand_off(open, first, spent);
    }

    fn hand_off(&mut self, open: &mut OpenLine, first: usize, spent: usize) {
        let last = self.stages.len().saturating_sub(1);
        let budget = self.limits.sequence.max(1);
        for Deferred {
            when,
            stage,
            sources,
        } in self.deferred.drain(..)
        {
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
            let start = Resume {
                stage,
                sources,
                cost,
            };
            let to = match when {
                ResumeWhen::InDimension(to) => to,
                ResumeWhen::Loaded(wait) => {
                    open.stages.push(WaitingStage { wait, start });
                    continue;
                }
            };
            self.world
                .get_resource_or_init::<DimMail>()
                .hand_off(CommandHandoff {
                    to,
                    output: open.output,
                    line: open.line.clone(),
                    origin: open.origin.clone(),
                    stage: start.stage,
                    sources: start.sources,
                    cost: start.cost,
                    player_run: open.player_run,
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
