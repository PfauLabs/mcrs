use std::{mem, ops::Range, time::Instant};

use bevy_app::SubApp;
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::ComponentId;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, MessageCursor, Messages};
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::{ScheduleLabel, SystemSet};
use bevy_ecs::system::{Query, Res, ResMut};
use bevy_ecs::world::{Mut, World};
use mcrs_engine_cell::{SubAppWorld, Tick};
use mcrs_minecraft_core::WorldDifficulty;
use mcrs_minecraft_engine_column_lifecycle::{
    ColumnCoverage, ColumnTraceLog, HotTicket, LoadCentres, TraceEvent,
};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_packet_events::{PacketIds, UnobservedPackets};
use mcrs_minecraft_engine_section::ColumnPosComponent;
use mcrs_minecraft_environment::{AdvanceTime, WorldClocks};
use mcrs_minecraft_profile_key::ServicesKeys;
use mcrs_voxel::{ColumnPos, SectionPos};

use crate::dimension_door::WorldSpawn;
use crate::dimension_stats::{DimensionSample, Measure, take_sample};
use crate::own_players::{OwnPlayers, OwnRow};
use mcrs_minecraft_engine_access::{BanList, EditBans, EditWhitelist, Whitelist};
use mcrs_minecraft_engine_bus::{ColumnRequest, EditClock, GameTime, WallClock};
use mcrs_minecraft_engine_channel::{
    ChooseSpawn, ClientOutput, CommandHandoff, CommandWaits, DimMail, ForeignPlayers, JoinPrepared,
    PrepareJoin, RosterRow, ShutdownRequest, SpawnChosen, ToDim,
};
use mcrs_minecraft_engine_column_streams::ColumnRequests;
use mcrs_minecraft_engine_columns::{
    ColumnLanding, ColumnProduction, ColumnStoreInput, ColumnStoreLink, ColumnStoreOutput,
    ColumnWant, GenerationAnswer, LandingPace,
};
use mcrs_minecraft_engine_dimension::GameRules;
use mcrs_minecraft_engine_dimension::{DimensionLabel, RunningDimensions};
use mcrs_minecraft_engine_dimensions::{DimensionAnswer, DimensionOrder, DimensionOrders};
use mcrs_minecraft_engine_player_flow::OrderedPlayer;
use mcrs_minecraft_engine_player_flow::PlayerSaveQueue;
use mcrs_minecraft_engine_player_flow::{Departure, PlayerTransfer};
use mcrs_minecraft_engine_player_state::{Arrival, DepartureRequest, DepartureRequests};
use mcrs_minecraft_engine_shared::{
    EditOps, InboundPackets, InboundPlayerDespawn, InboundPlayerPacket, InboundPlayerSpawn, OpList,
    OutboundPlayerLeft, OutboundPlayerReleased, SavedSpawn, ServerEdit, TileEvents, Weather,
};
use mcrs_minecraft_engine_tick::{BirthClock, GamePause, TickState, TickTiming};

#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub struct TickDimensions;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TickDimensionsSet {
    Route,
    Tick,
}

pub type DimWorld = SubAppWorld<DimInput, DimOutput>;

pub struct DimInput {
    pub(crate) save: Option<mcrs_minecraft_engine_columns::SaveRequest>,
    pub(crate) game_time: GameTime,
    pub(crate) wall_clock: WallClock,
    pub(crate) pause: GamePause,
    pub(crate) birth_clock: BirthClock,
    pub(crate) clocks: Option<WorldClocks>,
    pub(crate) advance_time: AdvanceTime,
    pub(crate) weather: Option<Weather>,
    pub(crate) difficulty: Option<WorldDifficulty>,
    pub(crate) ops: Option<OpList>,
    pub(crate) whitelist: Option<Whitelist>,
    pub(crate) bans: Option<BanList>,
    pub(crate) game_rules: Option<GameRules>,
    pub(crate) tick_state: Option<TickState>,
    pub(crate) tick_timing: Option<TickTiming>,
    pub(crate) dimensions: Option<RunningDimensions>,
    pub(crate) saved_spawn: Option<SavedSpawn>,
    pub(crate) services_keys: Option<ServicesKeys>,
    pub(crate) players: Option<Vec<RosterRow>>,
    pub(crate) control: Vec<ToDim>,
    pub(crate) serverbound: Vec<InboundPlayerPacket>,
    pub(crate) column_requests: Vec<ColumnRequest>,
    pub(crate) store_answers: Vec<ColumnStoreOutput>,
    pub(crate) generated_answers: Vec<GenerationAnswer>,
    pub(crate) dimension_answers: Vec<DimensionAnswer>,
    pub(crate) choose_spawn: Option<ChooseSpawn>,
    pub(crate) evict_to: Option<WorldSpawn>,
    pub(crate) measure: Measure,
}

#[derive(Default)]
pub struct DimOutput {
    pub(crate) idle: bool,
    pub(crate) client: ClientOutput,
    pub(crate) traces: Vec<TraceEvent>,
    pub(crate) departures: Vec<Departure>,
    pub(crate) prepared: Vec<JoinPrepared>,
    pub(crate) spawn_chosen: Vec<SpawnChosen>,
    pub(crate) wants_players: bool,
    pub(crate) roster: Vec<OwnRow>,
    pub(crate) clock_edits: Vec<EditClock>,
    pub(crate) whitelist_edits: Vec<EditWhitelist>,
    pub(crate) ban_edits: Vec<EditBans>,
    pub(crate) ops_edits: Vec<EditOps>,
    pub(crate) server_edits: Vec<ServerEdit>,
    pub(crate) shutdown_requests: Vec<ShutdownRequest>,
    pub(crate) dimension_orders: Vec<DimensionOrder>,
    pub(crate) store_inputs: Vec<ColumnStoreInput>,
    pub(crate) generation_asks: Vec<ColumnWant>,
    pub(crate) load_centres: Option<Vec<ColumnPos>>,
    pub(crate) coverage: Vec<ColumnCoverage>,
    pub(crate) player_save: Range<u64>,
    pub(crate) oldest_player_write: Option<u64>,
    pub(crate) failed_player_writes: Vec<u64>,
    pub(crate) sample: Option<DimensionSample>,
    pub(crate) unobserved: PacketIds,
}

impl DimOutput {
    pub(crate) fn merge(&mut self, other: Self) {
        self.client.append(other.client);
        self.departures.extend(other.departures);
        self.prepared.extend(other.prepared);
        self.spawn_chosen.extend(other.spawn_chosen);
        self.clock_edits.extend(other.clock_edits);
        self.whitelist_edits.extend(other.whitelist_edits);
        self.ban_edits.extend(other.ban_edits);
        self.ops_edits.extend(other.ops_edits);
        self.server_edits.extend(other.server_edits);
        self.shutdown_requests.extend(other.shutdown_requests);
        self.dimension_orders.extend(other.dimension_orders);
        self.unobserved = other.unobserved;
    }
}

#[derive(Resource, Default)]
pub(crate) struct DimInbox {
    control: Vec<ToDim>,
    serverbound: Vec<InboundPlayerPacket>,
}

impl DimInbox {
    fn is_empty(&self) -> bool {
        self.control.is_empty() && self.serverbound.is_empty()
    }
}

pub(crate) fn dim_world(sub_app: SubApp) -> DimWorld {
    SubAppWorld::new(sub_app, apply_input, take_output)
        .with_idle_check(is_idle)
        .with_opening(land_arrived_columns)
}

fn land_arrived_columns(world: &mut World) {
    let arrived = world
        .get_resource::<ColumnStoreLink>()
        .is_some_and(ColumnStoreLink::has_arrived);
    if !arrived {
        return;
    }
    let started = Instant::now();
    if let Err(error) = world.try_run_schedule(ColumnLanding) {
        tracing::warn!("the arrived columns have no landing schedule: {error}");
        return;
    }
    if let Some(mut pace) = world.get_resource_mut::<LandingPace>() {
        pace.record(started.elapsed());
    }
}

fn is_idle(world: &mut World) -> bool {
    world
        .get_resource::<DimInbox>()
        .is_none_or(DimInbox::is_empty)
        && world
            .get_resource::<Messages<ChooseSpawn>>()
            .is_none_or(Messages::is_empty)
        && world
            .get_resource::<ColumnRequests>()
            .is_none_or(|requests| requests.0.is_empty())
        && world
            .get_resource::<ColumnStoreLink>()
            .is_none_or(ColumnStoreLink::is_idle)
        && world
            .get_resource::<ColumnProduction>()
            .is_none_or(ColumnProduction::is_idle)
        && world
            .get_resource::<PlayerSaveQueue>()
            .is_none_or(PlayerSaveQueue::is_idle)
        && world
            .get_resource::<CommandWaits>()
            .is_none_or(CommandWaits::is_idle)
        && !holds_busy_entity(world)
}

fn holds_busy_entity(world: &World) -> bool {
    let busy: [Option<ComponentId>; 4] = [
        world.component_id::<Player>(),
        world.component_id::<HotTicket>(),
        world.component_id::<SectionPos>(),
        world.component_id::<ColumnPosComponent>(),
    ];
    let archetypes = world.archetypes();
    busy.iter().flatten().any(|id| {
        archetypes.component_index().get(id).is_some_and(|holding| {
            holding.keys().any(|&archetype| {
                archetypes
                    .get(archetype)
                    .is_some_and(|archetype| !archetype.is_empty())
            })
        })
    })
}

fn apply_input(world: &mut World, _tick: Tick, input: DimInput) {
    world.insert_resource(input.measure);
    if let Some(request) = input.save {
        world.insert_resource(request);
    }
    if let Some(mut time) = world.get_resource_mut::<GameTime>() {
        time.set_if_neq(input.game_time);
    }
    world.insert_resource(input.wall_clock);
    match world.get_resource_mut::<GamePause>() {
        Some(mut pause) => {
            pause.set_if_neq(input.pause);
        }
        None => world.insert_resource(input.pause),
    }
    world.insert_resource(input.birth_clock);
    if let Some(clocks) = input.clocks {
        world.insert_resource(clocks);
    }
    match world.get_resource_mut::<AdvanceTime>() {
        Some(mut advance_time) => {
            advance_time.set_if_neq(input.advance_time);
        }
        None => world.insert_resource(input.advance_time),
    }
    if let Some(weather) = input.weather {
        world.insert_resource(weather);
    }
    if let Some(difficulty) = input.difficulty {
        world.insert_resource(difficulty);
    }
    if let Some(ops) = input.ops {
        world.insert_resource(ops);
    }
    if let Some(whitelist) = input.whitelist {
        world.insert_resource(whitelist);
    }
    if let Some(bans) = input.bans {
        world.insert_resource(bans);
    }
    if let Some(game_rules) = input.game_rules {
        world.insert_resource(game_rules);
    }
    if let Some(tick_state) = input.tick_state {
        world.insert_resource(tick_state);
    }
    if let Some(tick_timing) = input.tick_timing {
        world.insert_resource(tick_timing);
    }
    if let Some(dimensions) = input.dimensions {
        world.insert_resource(dimensions);
    }
    if let Some(saved_spawn) = input.saved_spawn {
        world.insert_resource(saved_spawn);
    }
    if let Some(services_keys) = input.services_keys {
        world.insert_resource(services_keys);
    }
    if let Some(foreign) = world.get_resource_mut::<ForeignPlayers>() {
        foreign
            .map_unchanged(|foreign| &mut foreign.0)
            .set_if_neq(input.players.unwrap_or_default());
    }
    if let Some(mut inbox) = world.get_resource_mut::<DimInbox>() {
        queue(&mut inbox.control, input.control);
        queue(&mut inbox.serverbound, input.serverbound);
    }
    if !input.column_requests.is_empty()
        && let Some(mut requests) = world.get_resource_mut::<ColumnRequests>()
    {
        requests.0.extend(input.column_requests);
    }
    if !input.store_answers.is_empty()
        && let Some(mut store) = world.get_resource_mut::<ColumnStoreLink>()
    {
        store.receive(input.store_answers);
    }
    if !input.generated_answers.is_empty()
        && let Some(mut store) = world.get_resource_mut::<ColumnStoreLink>()
    {
        store.receive_generated(input.generated_answers);
    }
    for answer in input.dimension_answers {
        answer.deliver(world);
    }
    if let Some(ask) = input.choose_spawn {
        ask_first_spawn(world, ask);
    }
    if let Some(spawn) = input.evict_to {
        world.insert_resource(spawn);
    }
}

pub(crate) fn evict_players(
    spawn: Res<WorldSpawn>,
    players: Query<Entity, With<Player>>,
    mut departures: ResMut<DepartureRequests>,
) {
    for player in &players {
        if departures.destination(player).is_none() {
            departures.order(DepartureRequest {
                player,
                to: spawn.dimension.clone(),
                arrival: Arrival::at_world_spawn(spawn.transform),
            });
        }
    }
}

fn ask_first_spawn(world: &mut World, ask: ChooseSpawn) {
    if let Some(mut asks) = world.get_resource_mut::<Messages<ChooseSpawn>>() {
        asks.write(ask);
        return;
    }
    let [x, y, z] = ask.fallback.to_array();
    tracing::warn!("no plugin searches for the world spawn, so it is {x} {y} {z}");
    world.write_message(SpawnChosen { pos: ask.fallback });
}

fn queue<T>(held: &mut Vec<T>, arrived: Vec<T>) {
    if held.is_empty() {
        *held = arrived;
    } else {
        held.extend(arrived);
    }
}

fn take_output(world: &mut World, ran_since: Option<Instant>) -> DimOutput {
    let mut output = DimOutput {
        idle: ran_since.is_none(),
        ..DimOutput::default()
    };
    world.remove_resource::<mcrs_minecraft_engine_columns::SaveRequest>();
    world.remove_resource::<WorldSpawn>();
    mcrs_minecraft_engine_player_flow::depart_players(world, &mut output.departures);
    drain_into(world, &mut output.prepared);
    drain_into(world, &mut output.spawn_chosen);
    drain_into(world, &mut output.client.packets);
    if let Some(mut left) = world.get_resource_mut::<Messages<OutboundPlayerLeft>>() {
        output
            .client
            .left
            .extend(left.drain().map(|left| left.session));
    }
    if let Some(mut released) = world.get_resource_mut::<Messages<OutboundPlayerReleased>>() {
        output
            .client
            .released
            .extend(released.drain().map(|released| released.session));
    }
    drain_into(world, &mut output.client.tab.players);
    drain_into(world, &mut output.client.tab.nodes);
    if let Some(mut queue) = world.get_resource_mut::<PlayerSaveQueue>() {
        output.player_save = queue.requested();
        output.oldest_player_write = queue.oldest();
        output.failed_player_writes = queue.take_failed();
    }
    if let Some(log) = world.get_resource::<ColumnTraceLog>() {
        output.traces.extend(log.drain());
    }
    if let Some(mut events) = world.get_resource_mut::<TileEvents>() {
        output.client.tiles = events.take();
    }
    output.wants_players = world
        .get_resource::<CommandWaits>()
        .is_some_and(CommandWaits::is_ready);
    if let Some(mut own) = world.get_resource_mut::<OwnPlayers>() {
        output.roster = mem::take(&mut own.0);
        let departures = &output.departures;
        output.roster.retain(|row| {
            !departures
                .iter()
                .any(|departure| departure.session == row.session)
        });
    }
    if let Some(mut mail) = world.get_resource_mut::<DimMail>() {
        output.client.orders = mem::take(&mut mail.orders);
        output.clock_edits = mem::take(&mut mail.clock_edits);
        output.whitelist_edits = mem::take(&mut mail.whitelist_edits);
        output.ban_edits = mem::take(&mut mail.ban_edits);
        output.ops_edits = mem::take(&mut mail.ops_edits);
        output.server_edits = mem::take(&mut mail.server_edits);
        output.client.handoffs = mem::take(&mut mail.handoffs);
    }
    if let Some(mut orders) = world.get_resource_mut::<DimensionOrders>() {
        output.dimension_orders = std::mem::take(&mut orders.0);
    }
    drain_into(world, &mut output.shutdown_requests);
    drain_into(world, &mut output.client.views);
    drain_into(world, &mut output.client.column_versions);
    drain_into(world, &mut output.client.column_changes);
    drain_into(world, &mut output.client.positions);
    drain_into(world, &mut output.client.block_acks);
    if let Some(mut store) = world.get_resource_mut::<ColumnStoreLink>() {
        store.take_sent(&mut output.store_inputs);
        store.take_generation_asks(&mut output.generation_asks);
    }
    if world.is_resource_changed::<LoadCentres>() {
        output.load_centres = world
            .get_resource::<LoadCentres>()
            .map(|centres| centres.columns().to_vec());
    }
    output.sample = take_sample(world, ran_since);
    read_coverage(world, &mut output.coverage);
    output.unobserved = UnobservedPackets::refresh(world);
    output
}

#[derive(Resource, Default)]
struct CoverageCursor(MessageCursor<ColumnCoverage>);

fn read_coverage(world: &mut World, out: &mut Vec<ColumnCoverage>) {
    world.init_resource::<CoverageCursor>();
    world.resource_scope(|world, mut cursor: Mut<CoverageCursor>| {
        if let Some(messages) = world.get_resource::<Messages<ColumnCoverage>>() {
            out.extend(cursor.0.read(messages).copied());
        }
    });
}

fn drain_into<M: Message>(world: &mut World, out: &mut Vec<M>) {
    if let Some(mut messages) = world.get_resource_mut::<Messages<M>>() {
        out.extend(messages.drain());
    }
}

pub(crate) fn drain_dim_inbox(
    label: Res<DimensionLabel>,
    mut inbox: ResMut<DimInbox>,
    mut prepares: Option<ResMut<Messages<PrepareJoin>>>,
    mut prepared: ResMut<Messages<JoinPrepared>>,
    mut spawns: ResMut<Messages<InboundPlayerSpawn>>,
    mut despawns: ResMut<Messages<InboundPlayerDespawn>>,
    mut serverbound: ResMut<InboundPackets>,
    mut unobserved: ResMut<UnobservedPackets>,
    mut transfers: ResMut<Messages<PlayerTransfer>>,
    mut orders: ResMut<Messages<OrderedPlayer>>,
    mut handoffs: ResMut<Messages<CommandHandoff>>,
) {
    let inbox = &mut *inbox;
    for message in mem::take(&mut inbox.control) {
        match message {
            ToDim::Prepare(join) => match prepares.as_deref_mut() {
                Some(prepares) => {
                    prepares.write(join);
                }
                None => {
                    prepared.write(JoinPrepared {
                        dim: label.0,
                        session: join.session,
                        pose: join.pose,
                    });
                }
            },
            ToDim::Spawn(spawn) => {
                spawns.write(spawn);
            }
            ToDim::Despawn(despawn) => {
                despawns.write(despawn);
            }
            ToDim::Transfer(transfer) => {
                transfers.write(*transfer);
            }
            ToDim::Order(order) => {
                orders.write(order);
            }
            ToDim::Command(handoff) => {
                handoffs.write(*handoff);
            }
        }
    }
    for packet in &inbox.serverbound {
        unobserved.note(packet.id, packet.trigger);
    }
    queue(&mut serverbound.0, mem::take(&mut inbox.serverbound));
}

pub(crate) fn inbox_holds_messages(inbox: Res<DimInbox>) -> bool {
    !inbox.is_empty()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use bevy_ecs::entity::Entity;
    use mcrs_engine_cell::CellWorld;
    use mcrs_engine_store::{ChunkVersion, StoreInput, StoreOutput, VersionedChunk};
    use mcrs_minecraft_anvil::{StoredColumn, StoredSection};
    use mcrs_minecraft_chunk::ChunkBlocks;
    use mcrs_minecraft_chunk::voxel_palette::BiomePalette;
    use mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus;
    use mcrs_minecraft_engine_block_update::BlockPlaced;
    use mcrs_minecraft_engine_column_lifecycle::ColumnTicket;
    use mcrs_minecraft_engine_column_streams::ColumnStreams;
    use mcrs_minecraft_engine_columns::{ColumnStorePlugin, PendingColumnHeightmaps, SaveRequest};
    use mcrs_minecraft_engine_dimension::DimensionTypeConfig;
    use mcrs_minecraft_engine_section::{SectionIndex, SectionStage, SectionStates};
    use mcrs_minecraft_engine_tick::{PaceEdit, TickPace};
    use mcrs_minecraft_engine_world::{DimensionBundle, DimensionPlugin};
    use mcrs_minecraft_heightmap::ColumnHeightmapSet;
    use mcrs_minecraft_volume::ColumnLayout;
    use mcrs_voxel::BlockStateId;

    fn input(save: Option<SaveRequest>) -> DimInput {
        DimInput {
            save,
            game_time: GameTime(0),
            wall_clock: WallClock { unix_millis: 0 },
            pause: GamePause::Running,
            birth_clock: BirthClock(0),
            clocks: None,
            advance_time: AdvanceTime(true),
            weather: None,
            difficulty: None,
            ops: None,
            whitelist: None,
            bans: None,
            game_rules: None,
            tick_state: None,
            tick_timing: None,
            dimensions: None,
            saved_spawn: None,
            services_keys: None,
            players: None,
            control: Vec::new(),
            serverbound: Vec::new(),
            column_requests: Vec::new(),
            store_answers: Vec::new(),
            generated_answers: Vec::new(),
            dimension_answers: Vec::new(),
            choose_spawn: None,
            evict_to: None,
            measure: Measure::Nothing,
        }
    }

    #[test]
    fn a_save_request_lasts_one_tick_in_a_world_without_a_column_store() {
        let mut world = World::new();
        apply_input(&mut world, Tick::default(), input(Some(SaveRequest::Dirty)));
        assert!(world.contains_resource::<SaveRequest>());

        take_output(&mut world, None);
        assert!(!world.contains_resource::<SaveRequest>());
    }

    pub(crate) fn column_sub_app() -> (SubApp, Entity) {
        let mut sub_app = SubApp::new();
        sub_app.init_resource::<PendingColumnHeightmaps>();
        sub_app.insert_resource(GameTime(0));
        sub_app.add_message::<BlockPlaced>();
        sub_app.add_plugins(DimensionPlugin);
        sub_app.add_plugins(ColumnStorePlugin::<ColumnStreams>::default());
        sub_app
            .world_mut()
            .resource_mut::<ColumnStoreLink>()
            .generate_through_world();
        let dim = sub_app
            .world_mut()
            .spawn(DimensionBundle::new(
                "minecraft:overworld".parse().expect("a dimension key"),
                DimensionTypeConfig::new(0, 16),
            ))
            .id();
        (sub_app, dim)
    }

    #[test]
    fn a_paused_or_frozen_dimension_lands_its_columns() {
        let mut frozen = TickPace::new(20);
        frozen.edit(PaceEdit::Freeze);
        for (pause, pace) in [
            (GamePause::Running, TickPace::new(20)),
            (GamePause::Paused, TickPace::new(20)),
            (GamePause::Running, frozen),
        ] {
            let tick_state = pace.state();
            let column = ColumnPos::new(1, 2);
            let pos = SectionPos::new(column.x, 0, column.z);
            let (mut sub_app, dim) = column_sub_app();
            sub_app
                .world_mut()
                .write_message(ColumnTicket::Raise(column));
            let mut stored = StoredColumn::new(
                ChunkStatus::Full,
                0,
                ColumnHeightmapSet::new(ColumnLayout::new(0, 1).expect("a column extent")),
            );
            stored.sections = vec![StoredSection::new(
                ChunkBlocks::new(SectionStates::homogeneous(BlockStateId::AIR)),
                BiomePalette::default(),
                None,
                None,
            )];

            let mut world = dim_world(sub_app);
            let held = |save| DimInput {
                pause,
                tick_state: Some(tick_state),
                ..input(save)
            };
            let asked = world.tick(Tick(1), held(None)).store_inputs;
            assert!(
                asked
                    .iter()
                    .any(|input| matches!(input, StoreInput::Get { key } if *key == column))
            );
            world.tick(
                Tick(2),
                DimInput {
                    store_answers: vec![StoreOutput::Found {
                        key: column,
                        chunk: VersionedChunk {
                            version: ChunkVersion::default(),
                            chunk: stored,
                        },
                    }],
                    ..held(None)
                },
            );
            let world = world.sub_app_mut().world();
            let section = world
                .get::<SectionIndex>(dim)
                .and_then(|index| index.get(pos));
            assert_eq!(
                section.and_then(|section| world.get::<SectionStage>(section)),
                Some(&SectionStage::Loaded),
                "{pause:?} {tick_state:?}"
            );
        }
    }
}
