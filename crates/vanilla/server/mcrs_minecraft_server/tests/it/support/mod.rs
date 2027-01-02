use mcrs_engine_store::{DiskRead, VersionedChunk};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use bevy_app::{App, Last, Plugin};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::ResMut;
use bevy_ecs::world::World;
use bevy_state::state::State;
use mcrs_minecraft_assets::AppState;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_chunk::{ChunkBlocks, SectionStates};
use mcrs_minecraft_dimension_job_fixtures::TickEndJobs;
use mcrs_minecraft_dimension_key::registry_keys::{Dimension, DimensionType};
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_columns::BlockHeightmapPredicates;
use mcrs_minecraft_engine_dimension::{InDimension, RunningDimensions};
use mcrs_minecraft_engine_dimensions::{DimensionTemplate, FirstStart, StartList};
use mcrs_minecraft_engine_item::Dropped;
use mcrs_minecraft_engine_player_state::{
    ClientChatMode, ClientInfo, ClientLocale, ClientViewDistance, PlayerAppearance,
};
use mcrs_minecraft_engine_registries::{SelectedPacks, install_registries};
use mcrs_minecraft_engine_section::{
    RandomTickIndex, SectionIndex, SectionStage, SectionStageChanged, Ticking,
};
use mcrs_minecraft_engine_server::runner::between_ticks;
use mcrs_minecraft_engine_tick::{PauseRequest, PauseWish};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_heightmap::{HeightmapPredicates, heightmap_predicates};
use mcrs_minecraft_item::{ItemHoverMap, Items, Text};
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_stack::{Count, Kind};
use mcrs_minecraft_loot_table_bake::add_loot_tables;
use mcrs_minecraft_mob_effect::ActiveEffects;
use mcrs_minecraft_mob_effect::Effect;
use mcrs_minecraft_mob_effect::EffectDuration;
use mcrs_minecraft_mob_effect::EffectFlags;
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_protocol::client_information::ChatMode;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_registry_fixtures::{TestCorpus, TestLoaded, item_table, tag_members};
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_resource_id::Resolver;
use mcrs_minecraft_world_preset::FlatSettings;
use mcrs_minecraft_world_preset::chunk_generator::{ChunkGenerator, FlatChunkGenerator};
use mcrs_minecraft_world_preset::dimension::{DimensionEntries, DimensionEntry, bake};
use mcrs_minecraft_world_preset::world_preset::WorldPreset;

use bevy_math::{DVec3, Vec2};
use mcrs_command::Limits;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_command_engine::{CommandLimits, CommandPlugin};
use mcrs_minecraft_core::MainArm;
use mcrs_minecraft_engine_block::{BlockCommandsExt, BlockTurn};
use mcrs_minecraft_engine_bus::{
    BlockActionAck, ColumnAudience, ColumnChange, OutboundPlayerPacket,
};
use mcrs_minecraft_engine_player_flow::PersistedSnapshotExt;
use mcrs_minecraft_engine_session::{PlayerSession, Session};
use mcrs_minecraft_engine_shared::PersistedSnapshot;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_motion_state::{Rotation, Transform};
use mcrs_minecraft_nbt::{Compound, Tag};
use mcrs_minecraft_nbt_serde::from_compound;
use mcrs_minecraft_protocol::client_information::ClientInformation;
use mcrs_minecraft_protocol::client_information::{DisplayedSkinParts, ParticleStatus};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{CompressionThreshold, PackedPacket, PacketEncoder};
use mcrs_minecraft_protocol_clientbound::GameEventKind;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundChangeDifficulty;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundChatCommand, ServerboundClientInformation,
};
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_server::{
    VanillaBlockPlacePlugin, VanillaBlocksPlugin, VanillaChatPlugin, VanillaEntityPhysicsPlugin,
    VanillaItemEntityPlugin,
};
use mcrs_minecraft_simulation::CellWrite;
use mcrs_minecraft_vanilla_access::{AccessCommandsPlugin, AccessPlugin};
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_wire::Bounded;
use mcrs_voxel::{BlockPos, BlockStateId, SectionPos};

use crate::host_app::{self, PlayServer};
use crate::world::world_server::tick_host_until;

pub fn standalone_corpus() -> &'static (Blocks, Items) {
    &CORPUS.definitions
}

static LOADED: LazyLock<TestLoaded> = LazyLock::new(|| TestLoaded::with(add_loot_tables));

static HEIGHTMAP_PREDICATES: LazyLock<HeightmapPredicates> = LazyLock::new(|| {
    let tags = test_registries()
        .tags::<Block>()
        .expect("the block tags are loaded");
    heightmap_predicates(&standalone_corpus().0, &tags)
});

static CORPUS: LazyLock<TestCorpus> = LazyLock::new(|| TestCorpus::over(&LOADED.registries));

pub fn test_registries() -> &'static Registries {
    &LOADED.registries
}

pub fn test_item_table() -> ItemTable {
    CORPUS.item_table
}

pub fn selected_packs() -> SelectedPacks {
    SelectedPacks {
        known: LOADED.known_packs.clone(),
        ..SelectedPacks::default()
    }
}

pub fn insert_registries(app: &mut App) {
    let (blocks, items) = standalone_corpus();
    install_registries(
        app.world_mut(),
        test_registries().clone(),
        blocks.clone(),
        items.clone(),
    )
    .unwrap();
    app.insert_resource(test_item_table());
    app.insert_resource(BlockHeightmapPredicates(HEIGHTMAP_PREDICATES.clone()));
}

pub fn flat_template(dimension_type: impl std::fmt::Display) -> DimensionTemplate {
    DimensionTemplate {
        dimension_type: dimension_type
            .to_string()
            .parse()
            .expect("a dimension type is a valid identifier"),
        ..DimensionTemplate::from_generator(flat_without_layers())
    }
}

pub fn air_section() -> ChunkBlocks {
    ChunkBlocks::new(SectionStates::Homogeneous(BlockStateId::AIR))
}

pub fn flat_without_layers() -> ChunkGenerator {
    ChunkGenerator::Flat(FlatChunkGenerator {
        settings: FlatSettings::default(),
    })
}

pub fn dimension_type(name: impl std::fmt::Display) -> Id<DimensionType> {
    Resolver::id(test_registries(), &name.to_string().parse().unwrap())
        .unwrap_or_else(|error| panic!("the dimension type {name} is loaded: {error}"))
}

pub fn preset(name: impl std::fmt::Display) -> DimensionEntries {
    let presets = test_registries()
        .registry::<WorldPreset>()
        .expect("the presets are loaded");
    presets
        .by_name(&ResourceLocationBuf::read(&name.to_string()).unwrap())
        .and_then(|id| presets.get(id))
        .unwrap_or_else(|| panic!("the preset {name} is loaded"))
        .dimensions
        .clone()
}

pub fn baked(
    dimensions: &DimensionEntries,
    registries: &Registries,
) -> Vec<(ResourceKeyBuf<Dimension>, DimensionEntry)> {
    bake(dimensions, registries).expect("a list with an overworld bakes")
}

pub fn update_until_playing(app: &mut App) {
    let deadline = Instant::now() + Duration::from_secs(45);
    while *app.world().resource::<State<AppState>>().get() != AppState::Playing {
        assert!(Instant::now() < deadline, "never reached Playing");
        app.update();
    }
}

pub fn start_list_is_open(app: &App) -> bool {
    let running = app.world().resource::<RunningDimensions>();
    let mut listed = app.world().resource::<StartList>().iter();
    listed.all(|row| running.find(&row.key).is_some())
}

pub fn open_start_list(app: &mut App) {
    update_until_playing(app);
    host_app::carry_out_orders_until(app, |app| start_list_is_open(app));
    between_ticks(app);
}

pub fn finish_first_start(app: &mut App) {
    tick_host_until(app, "the end of the first start", |app| {
        !app.world().contains_resource::<FirstStart>()
    });
}

pub fn update_until_open(app: &mut App) {
    open_start_list(app);
    finish_first_start(app);
    app.update();
}

pub fn client_info_with_view_distance(view_distance: u8) -> ClientInfo {
    ClientInfo {
        view_distance: ClientViewDistance(view_distance),
        appearance: PlayerAppearance {
            skin_parts: DisplayedSkinParts::new(),
            main_arm: MainArm::Right,
        },
        chat_mode: ClientChatMode(ChatMode::Enabled),
        locale: ClientLocale("en_us".into()),
    }
}

pub fn joining_snapshot(
    position: DVec3,
    rotation: Vec2,
    client_info: Option<ClientInfo>,
) -> PersistedSnapshot {
    let mut snapshot = PersistedSnapshot::default();
    snapshot.insert_transform(Transform {
        translation: position,
        rotation: Rotation::new(rotation.x, rotation.y),
    });
    if let Some(info) = client_info {
        snapshot.insert_client_info(&info);
    }
    snapshot
}

pub use mcrs_minecraft_region_disk::{CorpusBlockStates, RegistryBiomes};

pub use mcrs_minecraft_worldgen_staging::SectionData;

pub fn column_sections(
    mut saved: Vec<mcrs_minecraft_anvil::Section>,
    y_sections: &[i32],
) -> Vec<Option<SectionData>> {
    y_sections
        .iter()
        .map(|&y| {
            let (blocks, biomes) = saved
                .extract_if(.., |section| i32::from(section.y) == y)
                .next()
                .map(|section| (section.block_states, section.biomes))
                .unwrap_or_default();
            Some((blocks.unwrap_or_default(), biomes.unwrap_or_default()))
        })
        .collect()
}

pub fn saved_block_entities(
    chunk: &mcrs_minecraft_anvil::Chunk,
) -> Result<Vec<mcrs_minecraft_block_entity::TypedBlockEntity>, mcrs_minecraft_nbt::Error> {
    chunk
        .block_entities
        .iter()
        .map(mcrs_minecraft_block_entity::TypedBlockEntity::from_compound)
        .collect()
}

#[derive(Debug, PartialEq)]
pub enum LevelStep {
    Login,
    Respawn { data_to_keep: u8 },
    OpLevel(i8),
    Commands,
    Position,
    Abilities,
    Time,
    ChunkLoadStart,
    TickingState,
    FrozenTicks,
}

pub fn level_steps(packets: &[PacketPayload]) -> Vec<LevelStep> {
    packets
        .iter()
        .filter_map(|packet| match packet {
            PacketPayload::PlayerLogin(_) => Some(LevelStep::Login),
            PacketPayload::Respawn(respawn) => Some(LevelStep::Respawn {
                data_to_keep: respawn.data_to_keep.into(),
            }),
            PacketPayload::OpLevelEntityEvent(event) => {
                Some(LevelStep::OpLevel(event.entity_status))
            }
            PacketPayload::Commands { .. } => Some(LevelStep::Commands),
            PacketPayload::PlayerPosition(_) => Some(LevelStep::Position),
            PacketPayload::PlayerAbilities(_) => Some(LevelStep::Abilities),
            PacketPayload::SetTime(_) => Some(LevelStep::Time),
            PacketPayload::GameEvent(event)
                if matches!(event.game_event, GameEventKind::LevelChunksLoadStart) =>
            {
                Some(LevelStep::ChunkLoadStart)
            }
            PacketPayload::TickingState(_) => Some(LevelStep::TickingState),
            PacketPayload::TickingStep(_) => Some(LevelStep::FrozenTicks),
            _ => None,
        })
        .collect()
}

pub fn op_statuses(packets: &[PacketPayload]) -> Vec<i8> {
    level_steps(packets)
        .into_iter()
        .filter_map(|step| match step {
            LevelStep::OpLevel(status) => Some(status),
            _ => None,
        })
        .collect()
}

pub fn changes(packets: &[PacketPayload]) -> Vec<ClientboundChangeDifficulty> {
    packets
        .iter()
        .filter_map(|packet| match packet {
            PacketPayload::ChangeDifficulty(change) => Some(*change),
            _ => None,
        })
        .collect()
}

pub fn chats(packets: &[PacketPayload]) -> Vec<Text<Named>> {
    packets
        .iter()
        .filter_map(|packet| match packet {
            PacketPayload::SystemChat { content, .. } => {
                Some(content.clone().map(&ItemHoverMap).unwrap())
            }
            _ => None,
        })
        .collect()
}

pub fn reply(key: &'static str) -> Text<Named> {
    Text::translate(key, Vec::<Text<Named>>::new())
}

pub fn stone_items() -> ItemTable {
    item_table(["air", "stone"].map(|name| {
        (
            format!("minecraft:{name}"),
            r#"{"minecraft:max_stack_size": 64}"#,
        )
    }))
}

pub enum Out {
    Packet(OutboundPlayerPacket),
    Change(ColumnChange),
    Ack(BlockActionAck),
}

#[derive(Resource, Default)]
pub struct Captured(pub Vec<Out>);

#[derive(Clone)]
pub struct CapturePlugin;

impl Plugin for CapturePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Captured>();
        app.add_systems(Last, capture.before(TickEndJobs));
    }
}

fn capture(
    mut packets: MessageReader<OutboundPlayerPacket>,
    mut changes: MessageReader<ColumnChange>,
    mut acks: MessageReader<BlockActionAck>,
    mut captured: ResMut<Captured>,
) {
    captured.0.extend(packets.read().cloned().map(Out::Packet));
    captured.0.extend(changes.read().cloned().map(Out::Change));
    captured.0.extend(acks.read().copied().map(Out::Ack));
}

pub fn add_placing_plugins(app: &mut App) {
    app.add_plugins((
        VanillaBlocksPlugin,
        VanillaEntityPhysicsPlugin,
        VanillaItemEntityPlugin,
        VanillaBlockPlacePlugin,
    ));
}

pub fn placing_app_with(table: ItemTable) -> App {
    let mut app = host_app::make_host_app();
    app.insert_resource(table);
    add_placing_plugins(&mut app);
    app
}

pub fn write_block(world: &mut World, pos: BlockPos, state: BlockStateId, flags: BlockUpdateFlags) {
    let write = CellWrite {
        flags,
        ..CellWrite::set(pos, state)
    };
    world
        .commands()
        .apply_blocks(BlockTurn::Write([write].into_iter().collect()));
    world.flush();
}

pub fn ticks(server: &mut PlayServer, n: usize) -> Vec<Out> {
    server.ticks_all_to(n, take_captured).1
}

pub fn set_game_mode(server: &PlayServer, player: Entity, mode: GameMode) {
    server.at_tick_start(move |world| {
        world.get_mut::<PlayerGameMode>(player).unwrap().0 = mode;
    });
}

pub fn give_effect(
    server: &PlayServer,
    player: Entity,
    kind: MobEffect,
    amplifier: u8,
    duration: u32,
) {
    let effect = Effect::new(
        kind,
        amplifier,
        EffectDuration::Ticks(duration),
        EffectFlags::default(),
    );
    let mut effects = ActiveEffects::default();
    let _ = effects.add(effect, &mut Vec::new());
    server.at_tick_start(move |world| {
        world.entity_mut(player).insert(effects);
    });
}

pub fn game_mode_of(world: &mut World, player: Entity) -> GameMode {
    world.get::<PlayerGameMode>(player).unwrap().0
}

#[derive(Clone, Copy)]
pub struct Pose {
    pub position: DVec3,
    pub pending: Option<i32>,
}

pub fn pose(world: &World, player: Entity) -> Pose {
    Pose {
        position: world.get::<Transform>(player).unwrap().translation,
        pending: host_app::pending_teleport(world, player).map(|(id, _)| id),
    }
}

pub fn take_captured(world: &mut World) -> Vec<Out> {
    std::mem::take(&mut world.resource_mut::<Captured>().0)
}

pub fn access_server(access: AccessPlugin) -> PlayServer {
    let mut app = host_app::make_host_app();
    app.insert_resource(CommandLimits(Limits::default()));
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaChatPlugin);
    app.add_plugins(VanillaCommandsPlugin);
    app.add_plugins(AccessCommandsPlugin);
    app.add_plugins(access);
    PlayServer::start_in(
        app,
        &[("minecraft:overworld", "minecraft:overworld")],
        &[(ADMIN, 3), (GAMEMASTER, 2)],
        0,
    )
}

pub const ADMIN: Uuid = Uuid::from_u128(1);
pub const GAMEMASTER: Uuid = Uuid::from_u128(2);

pub fn replies(server: &mut PlayServer, anchor: Entity, line: &str) -> Vec<Text<Named>> {
    let packets = server.send(
        anchor,
        &ServerboundChatCommand {
            command: Bounded(line),
        },
    );
    chats(&packets)
}

pub fn temp_file(prefix: &str, test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("{prefix}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(test);
    let _ = std::fs::remove_file(&path);
    path
}

pub fn named(key: &'static str, name: &str) -> Text<Named> {
    Text::translate(key, vec![Text::plain(name.to_owned())])
}

pub fn unwrapped(reply: &Text<Named>) -> &Text<Named> {
    match (&reply.content, reply.extra.as_slice()) {
        (mcrs_minecraft_text::TextContent::Text { text, .. }, [line]) if text.is_empty() => line,
        _ => reply,
    }
}

pub fn failed(key: &'static str) -> Text<Named> {
    crate::command::commands::red(reply(key))
}

pub fn row(failed: &mut Vec<String>, name: &str, check: impl FnOnce()) {
    if let Err(payload) = catch_unwind(AssertUnwindSafe(check)) {
        let message = payload
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| payload.downcast_ref::<&str>().copied())
            .unwrap_or("panicked");
        failed.push(format!("{name}: {message}"));
    }
}

pub fn rows_hold(failed: Vec<String>) {
    assert!(
        failed.is_empty(),
        "failing rows, the first is the cause:\n{}",
        failed.join("\n")
    );
}

pub fn stack(id: &str, count: i32) -> Compound {
    let mut stack = Compound::new();
    stack.insert("id", id.to_owned());
    stack.insert("count", count);
    stack
}

pub fn slot_stack(slot: i8, id: &str, count: i32) -> Tag {
    let mut stack = stack(id, count);
    stack.insert("Slot", slot);
    Tag::Compound(stack)
}

pub fn client_information(
    view_distance: u8,
    chat_mode: ChatMode,
) -> ServerboundClientInformation<'static> {
    ServerboundClientInformation(ClientInformation {
        locale: "en_us",
        view_distance,
        chat_mode,
        chat_colors: true,
        displayed_skin_parts: DisplayedSkinParts::from_bits(0x7f),
        main_arm: MainArm::Right,
        enable_text_filtering: false,
        allow_server_listings: true,
        particle_status: ParticleStatus::All,
    })
}

pub fn session_count(app: &mut App) -> usize {
    app.world_mut()
        .query::<&Session>()
        .iter(app.world())
        .count()
}

pub fn block_definitions() -> &'static BlockDefinitions {
    &standalone_corpus().0.0
}

pub fn player_display_name(player: &str, uuid: Uuid) -> Text<Named> {
    use mcrs_minecraft_text::{ClickEvent, HoverEvent, Style};
    let mut text = Text::plain(player.to_owned()).styled(
        Style::new()
            .click(ClickEvent::SuggestCommand {
                command: format!("/tell {player} ").into(),
            })
            .insertion(player.to_owned()),
    );
    text.style.hover_event = Some(HoverEvent::ShowEntity {
        id: ResourceKeyBuf::from_location(ResourceLocationBuf::new("minecraft", "player").unwrap()),
        uuid,
        name: Some(Text::plain(player.to_owned())),
    });
    text
}

pub fn run_case<F: FnOnce()>(failed: &mut Vec<String>, check: F) {
    row(failed, std::any::type_name::<F>(), check);
}

pub const WATCHER: PlayerSession = PlayerSession(u32::MAX);

pub fn hears(holder: PlayerSession, change: &ColumnChange) -> bool {
    let beside_the_event = || match change.audience {
        ColumnAudience::Holders { near, .. } => {
            near.map(|pos| DVec3::new(f64::from(pos.x), f64::from(pos.y), f64::from(pos.z)))
        }
        ColumnAudience::Everyone | ColumnAudience::Newcomers => None,
    };
    change.audience.reaches(holder, beside_the_event)
}

fn can_break_text(blocks: &str) -> mcrs_minecraft_text::Text {
    let snbt = format!(
        r#"{{text:"x",italic:false,hover_event:{{action:"show_item",id:"minecraft:stick",components:{{"minecraft:can_break":{{blocks:{blocks}}}}}}}}}"#
    );
    let tag = mcrs_minecraft_snbt::parse_compound(&snbt).expect("the text is SNBT");
    from_compound(&tag).expect("the text reads")
}

pub(crate) fn sand_as_tag_and_as_members() -> (mcrs_minecraft_text::Text, mcrs_minecraft_text::Text)
{
    let members = tag_members::<Block>(test_registries(), "minecraft:sand").join("\",\"");
    (
        can_break_text("\"#minecraft:sand\""),
        can_break_text(&format!("[\"{members}\"]")),
    )
}

pub(crate) fn set_host(server: &mut PlayServer, wish: PauseWish) {
    server
        .app
        .world_mut()
        .resource_mut::<PauseRequest>()
        .set_host(wish);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct StackValue {
    pub(crate) item: Item,
    pub(crate) count: u8,
}

pub(crate) fn read_stack_value(world: &World, stack: Entity) -> StackValue {
    let stack = world.entity(stack);
    let kind = stack.get::<Kind>().unwrap();
    StackValue {
        item: Item::from_protocol_id(kind.0).unwrap(),
        count: stack.get::<Count>().unwrap().get(),
    }
}

pub(crate) fn dropped(world: &mut World) -> Vec<StackValue> {
    let stacks: Vec<Entity> = world
        .query_filtered::<Entity, With<Dropped>>()
        .iter(world)
        .collect();
    let mut dropped: Vec<StackValue> = stacks
        .into_iter()
        .map(|stack| read_stack_value(world, stack))
        .collect();
    dropped.sort_unstable();
    dropped
}

pub(crate) fn packed(packet: &[u8]) -> PackedPacket {
    PackedPacket::pack(
        packet,
        CompressionThreshold(0),
        &mut PacketEncoder::default(),
    )
    .expect("the packet packs")
}

pub fn add_section(world: &mut World, dimension: Entity, pos: BlockPos) {
    let section_pos = SectionPos::from(pos);
    if world
        .get::<SectionIndex>(dimension)
        .unwrap()
        .blocks(section_pos)
        .is_some()
    {
        return;
    }
    let section = world
        .spawn((section_pos, InDimension(dimension), SectionStage::Loaded))
        .id();
    let mut random_ticks = world.remove_resource::<RandomTickIndex>();
    let mut index = world.get_mut::<SectionIndex>(dimension).unwrap();
    index.insert(section_pos, section);
    index.land(
        section_pos,
        section,
        air_section(),
        random_ticks.as_mut(),
        Ticking::Static,
    );
    if let Some(random_ticks) = random_ticks {
        world.insert_resource(random_ticks);
    }
    world.write_message(SectionStageChanged::spawned(
        section,
        section_pos,
        dimension,
        SectionStage::Loaded,
    ));
}

pub fn found<C>(read: DiskRead<C>) -> Option<VersionedChunk<C>> {
    match read {
        DiskRead::Missing => None,
        DiskRead::Found(chunk) | DiskRead::Recovered(chunk) => Some(chunk),
    }
}
