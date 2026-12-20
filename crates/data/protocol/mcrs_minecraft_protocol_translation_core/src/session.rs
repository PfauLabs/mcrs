use std::collections::{HashMap, HashSet};

use alloc::string::String;
use alloc::vec::Vec;

use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::bytes::BytesMut;
use mcrs_minecraft_protocol::configuration::ClientboundRegistryData;
use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::{ConnectionState, PacketSide};
use mcrs_minecraft_random::zoom::FiddleCache;

use crate::data::ids::v778::{
    configuration_clientbound, configuration_serverbound, login_clientbound, login_serverbound,
    play_clientbound, play_serverbound,
};
use crate::editor::Edits;
use crate::facts::{ReaderFacts, Tracked, WriterFacts};
use crate::npc::{Npcs, PlayerRotation};
use crate::plan::Plan;
use crate::remap::Remaps;
use crate::schema::Schema;
use crate::translate_error::{MALFORMED, TranslateError};

const DEFAULT_ENTITY_CAP: usize = 4096;

const DIMENSION_TYPE: &str = "minecraft:dimension_type";
const MIN_Y: &str = "min_y";
const HEIGHT: &str = "height";
const LOGIN_HEAD_BYTES: usize = 5;
const LOGIN_LIMITS: usize = 3;
const LOGIN_FLAGS: usize = 3;

const NATIVE_LOGIN_FINISHED: i32 = login_clientbound::LOGIN_FINISHED;
const NATIVE_FINISH_CONFIGURATION: i32 = configuration_clientbound::FINISH_CONFIGURATION;
const NATIVE_START_CONFIGURATION: i32 = play_clientbound::START_CONFIGURATION;
const NATIVE_LOGIN: i32 = play_clientbound::LOGIN;
const NATIVE_LOGIN_ACKNOWLEDGED: i32 = login_serverbound::LOGIN_ACKNOWLEDGED;
const NATIVE_FINISH_CONFIGURATION_ACKNOWLEDGED: i32 =
    configuration_serverbound::FINISH_CONFIGURATION;
const NATIVE_CONFIGURATION_ACKNOWLEDGED: i32 = play_serverbound::CONFIGURATION_ACKNOWLEDGED;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    hashed_seed: Option<i64>,
    entity_cap: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hashed_seed: None,
            entity_cap: DEFAULT_ENTITY_CAP,
        }
    }
}

impl Settings {
    #[must_use]
    pub fn with_hashed_seed(self, hashed_seed: i64) -> Self {
        Self {
            hashed_seed: Some(hashed_seed),
            ..self
        }
    }

    #[must_use]
    pub fn with_entity_cap(self, entity_cap: usize) -> Self {
        Self { entity_cap, ..self }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Login,
    Configuration,
    Game,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counters {
    pub translated: u64,
    pub dropped: u64,
    pub degraded: u64,
    pub pruned: u64,
    pub emulated: u64,
    pub entity_cap_reached: u64,
    pub resynced: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Plans {
    pub(crate) configuration_down: Plan,
    pub(crate) game_down: Plan,
    pub(crate) configuration_up: Plan,
    pub(crate) game_up: Plan,
    pub(crate) game_native: Plan,
}

impl Plans {
    #[must_use]
    pub(crate) fn new(newer: Schema, older: Schema) -> Option<Self> {
        let down = |state| Plan::new(newer, older, state, PacketSide::Clientbound).ok();
        let up = |state| Plan::new(older, newer, state, PacketSide::Serverbound).ok();
        Some(Self {
            configuration_down: down(ConnectionState::Configuration)?,
            game_down: down(ConnectionState::Game)?,
            configuration_up: up(ConnectionState::Configuration)?,
            game_up: up(ConnectionState::Game)?,
            game_native: Plan::new(
                newer,
                Schema::native(),
                ConnectionState::Game,
                PacketSide::Clientbound,
            )
            .ok()?,
        })
    }

    #[must_use]
    pub fn down(&self, phase: Phase) -> Option<Plan> {
        match phase {
            Phase::Login => None,
            Phase::Configuration => Some(self.configuration_down),
            Phase::Game => Some(self.game_down),
        }
    }

    #[must_use]
    pub fn play_down(&self) -> Plan {
        self.game_down
    }

    #[must_use]
    pub fn native_play(&self) -> Plan {
        self.game_native
    }

    #[must_use]
    pub fn up(&self, phase: Phase) -> Option<Plan> {
        match phase {
            Phase::Login => None,
            Phase::Configuration => Some(self.configuration_up),
            Phase::Game => Some(self.game_up),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct HopContext {
    pub newer: Schema,
    pub older: Schema,
    pub down: Remaps,
    pub up: Remaps,
    pub plans: Plans,
}

impl HopContext {
    #[must_use]
    pub fn new(newer: Schema, older: Schema) -> Option<Self> {
        Some(Self {
            newer,
            older,
            down: Remaps::new(newer, older)?,
            up: Remaps::new(older, newer)?,
            plans: Plans::new(newer, older)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transitions {
    pub(crate) configuration: i32,
    pub(crate) game: i32,
    pub(crate) reconfiguration: i32,
    pub(crate) login: Option<i32>,
}

impl Transitions {
    #[must_use]
    pub(crate) fn new(schema: Schema, side: PacketSide) -> Option<Self> {
        let native = Schema::native();
        let id = |state, id| {
            Plan::new(native, schema, state, side)
                .ok()
                .and_then(|plan| plan.renumber(id).ok())
        };
        Some(match side {
            PacketSide::Clientbound => Self {
                configuration: id(ConnectionState::Login, NATIVE_LOGIN_FINISHED)?,
                game: id(ConnectionState::Configuration, NATIVE_FINISH_CONFIGURATION)?,
                reconfiguration: id(ConnectionState::Game, NATIVE_START_CONFIGURATION)?,
                login: Some(id(ConnectionState::Game, NATIVE_LOGIN)?),
            },
            PacketSide::Serverbound => Self {
                configuration: id(ConnectionState::Login, NATIVE_LOGIN_ACKNOWLEDGED)?,
                game: id(
                    ConnectionState::Configuration,
                    NATIVE_FINISH_CONFIGURATION_ACKNOWLEDGED,
                )?,
                reconfiguration: id(ConnectionState::Game, NATIVE_CONFIGURATION_ACKNOWLEDGED)?,
                login: None,
            },
        })
    }

    #[must_use]
    pub fn next(self, phase: Phase, id: i32) -> Phase {
        match phase {
            Phase::Login if id == self.configuration => Phase::Configuration,
            Phase::Configuration if id == self.game => Phase::Game,
            Phase::Game if id == self.reconfiguration => Phase::Configuration,
            phase => phase,
        }
    }

    #[must_use]
    pub fn is_login(self, phase: Phase, id: i32) -> bool {
        phase == Phase::Game && self.login == Some(id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InboundState {
    pub pending_teleport: Option<i32>,
    pub ticks_since_use: u8,
}

impl Default for InboundState {
    fn default() -> Self {
        Self {
            pending_teleport: None,
            ticks_since_use: u8::MAX,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Dimensions {
    pub min_y: Vec<Option<i32>>,
    pub height: Vec<Option<i32>>,
    pub biome_count: Option<usize>,
    pub level_min_y: Option<i32>,
    pub level_height: Option<i32>,
}

impl Dimensions {
    pub fn enter(&mut self, dimension_type: i32) {
        let id = usize::try_from(dimension_type).ok();
        self.level_min_y = id.and_then(|id| self.min_y.get(id).copied().flatten());
        self.level_height = id.and_then(|id| self.height.get(id).copied().flatten());
    }

    pub fn enter_login(&mut self, body: &[u8]) -> Result<(), TranslateError> {
        let mut input = body.get(LOGIN_HEAD_BYTES..).ok_or(MALFORMED)?;
        for _ in 0..length(&mut input)? {
            let name = length(&mut input)?;
            input = input.get(name..).ok_or(MALFORMED)?;
        }
        for _ in 0..LOGIN_LIMITS {
            VarInt::decode(&mut input).map_err(|_| MALFORMED)?;
        }
        input = input.get(LOGIN_FLAGS..).ok_or(MALFORMED)?;
        self.enter(VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0);
        Ok(())
    }

    pub fn enter_respawn(&mut self, body: &[u8]) -> Result<(), TranslateError> {
        let mut input = body;
        self.enter(VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0);
        Ok(())
    }

    pub fn read_dimension_types(&mut self, body: &[u8]) -> Result<(), TranslateError> {
        let mut name = body;
        if <&str>::decode(&mut name).map_err(|_| MALFORMED)? != DIMENSION_TYPE {
            return Ok(());
        }
        let mut input = body;
        let data = ClientboundRegistryData::decode(&mut input).map_err(|_| MALFORMED)?;
        let int = |key| {
            data.entries
                .iter()
                .map(|entry| {
                    let tag = entry.data.as_deref().ok_or(MALFORMED)?;
                    Ok(NbtTag::extract_compound(tag).and_then(|body| body.get_int(key)))
                })
                .collect::<Result<_, TranslateError>>()
        };
        self.min_y = int(MIN_Y)?;
        self.height = int(HEIGHT)?;
        Ok(())
    }
}

fn length(input: &mut &[u8]) -> Result<usize, TranslateError> {
    usize::try_from(VarInt::decode(input).map_err(|_| MALFORMED)?.0).map_err(|_| MALFORMED)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegistryHold {
    Held,
    InVersion,
    Absent,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClockState {
    pub game_time: i64,
    pub total: i64,
    pub partial: f32,
    pub rate: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorldClock {
    pub state: Option<ClockState>,
    pub day_time: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Anger {
    pub entity: i32,
    pub index: u8,
    pub end: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InteractAt {
    pub entity: i32,
    pub hand: i32,
}

#[derive(Clone, Debug)]
pub struct SessionState {
    pub hashed_seed: Option<i64>,
    pub entity_cap: usize,
    pub hops: Vec<HopContext>,
    pub source_down: Transitions,
    pub target_down: Transitions,
    pub target_up: Transitions,
    pub phase: Phase,
    pub dimensions: Dimensions,
    pub player: Option<i32>,
    pub entities: HashMap<i32, u32>,
    pub jukebox_windows: Vec<i32>,
    pub game_time: i64,
    pub angers: Vec<Anger>,
    pub hidden_mount_screen: Option<i32>,
    pub held_registry_data: Vec<u8>,
    pub closer_water_fog: Vec<i32>,
    pub underwater_music: Vec<i32>,
    pub world_clock: WorldClock,
    pub spectator: bool,
    pub interact_at: Option<InteractAt>,
    pub player_rotation: PlayerRotation,
    pub npcs: Npcs,
    pub reader_facts: Tracked<ReaderFacts>,
    pub held: Vec<u8>,
    pub scratch: Vec<u8>,
    pub fiddles: FiddleCache,
    pub decorated_pot_patterns: Vec<Option<u16>>,
    pub writer_facts: Tracked<WriterFacts>,
    pub synced_registries: HashMap<i32, HashSet<String>>,
    pub chain: [Vec<u8>; 2],
    pub edits: Edits,
    pub inbound_bodies: BytesMut,
    pub counters: Counters,
    pub inbound: InboundState,
}

impl SessionState {
    #[must_use]
    pub fn new(settings: Settings, source: Schema, target: Schema) -> Option<Self> {
        let route: Vec<Schema> = Schema::all()
            .rev()
            .filter(|schema| target <= *schema && *schema <= source)
            .collect();
        let hops = route
            .windows(2)
            .map(|pair| match pair {
                [newer, older] => HopContext::new(*newer, *older),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        if hops.is_empty() {
            return None;
        }
        Some(Self {
            hashed_seed: settings.hashed_seed,
            entity_cap: settings.entity_cap,
            hops,
            source_down: Transitions::new(source, PacketSide::Clientbound)?,
            target_down: Transitions::new(target, PacketSide::Clientbound)?,
            target_up: Transitions::new(target, PacketSide::Serverbound)?,
            phase: Phase::Login,
            dimensions: Dimensions::default(),
            player: None,
            entities: HashMap::new(),
            jukebox_windows: Vec::new(),
            game_time: 0,
            angers: Vec::new(),
            hidden_mount_screen: None,
            held_registry_data: Vec::new(),
            closer_water_fog: Vec::new(),
            underwater_music: Vec::new(),
            world_clock: WorldClock::default(),
            spectator: false,
            interact_at: None,
            player_rotation: PlayerRotation::default(),
            npcs: Npcs::default(),
            reader_facts: Tracked::default(),
            held: Vec::new(),
            scratch: Vec::new(),
            fiddles: FiddleCache::default(),
            decorated_pot_patterns: Vec::new(),
            writer_facts: Tracked::default(),
            synced_registries: HashMap::new(),
            chain: [Vec::new(), Vec::new()],
            edits: Edits::default(),
            inbound_bodies: BytesMut::new(),
            counters: Counters::default(),
            inbound: InboundState::default(),
        })
    }

    pub fn leave_game(&mut self) {
        self.entities.clear();
        self.player = None;
        self.game_time = 0;
        self.angers.clear();
        self.hidden_mount_screen = None;
        self.world_clock = WorldClock::default();
    }

    pub fn note_synced_registry(&mut self, target: Schema, registry: &str) {
        let synced = self.synced_registries.entry(target.protocol()).or_default();
        if !synced.contains(registry) {
            synced.insert(registry.to_owned());
        }
    }

    #[must_use]
    pub fn registry_hold(&self, target: Schema, registry: &str) -> RegistryHold {
        let synced = self
            .synced_registries
            .get(&target.protocol())
            .is_some_and(|names| names.contains(registry));
        if synced || target.holds_static_registry(registry) {
            RegistryHold::Held
        } else if target.has_data_registry(registry) {
            RegistryHold::InVersion
        } else {
            RegistryHold::Absent
        }
    }

    pub fn count_drop(&mut self) {
        self.counters.dropped = self.counters.dropped.saturating_add(1);
    }

    pub fn count_degraded(&mut self, count: u64) {
        self.counters.degraded = self.counters.degraded.saturating_add(count);
    }

    pub fn count_pruned(&mut self, count: u64) {
        self.counters.pruned = self.counters.pruned.saturating_add(count);
    }

    pub fn count_emulation(&mut self) {
        self.counters.emulated = self.counters.emulated.saturating_add(1);
    }
}

pub fn drop_unmapped(state: &mut SessionState, plan: Option<Plan>, id: i32) -> Translated {
    match plan.map(|plan| plan.renumber(id)) {
        Some(Err(TranslateError::MissingMapping { .. })) => {
            state.count_drop();
            Translated::Written
        }
        _ => Translated::Unchanged,
    }
}
