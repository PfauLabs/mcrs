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

use crate::editor::Edits;
use crate::facts::{ReaderFacts, Tracked, WriterFacts};
use crate::plan::Plan;
use crate::remap::Remaps;
use crate::schema::Schema;
use crate::spawn_info::{SpawnInfo, split_login};
use crate::translate_error::{MALFORMED, TranslateError};
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::{
    configuration_clientbound, login_clientbound, play_clientbound,
};
use mcrs_minecraft_protocol_serverbound::packet_ids::v778::{
    configuration_serverbound, login_serverbound, play_serverbound,
};

const DEFAULT_ENTITY_CAP: usize = 4096;

const DIMENSION_TYPE: &str = "minecraft:dimension_type";
const MIN_Y: &str = "min_y";
const HEIGHT: &str = "height";

const NATIVE_LOGIN_FINISHED: i32 = login_clientbound::LOGIN_FINISHED;
const NATIVE_FINISH_CONFIGURATION: i32 = configuration_clientbound::FINISH_CONFIGURATION;
const NATIVE_START_CONFIGURATION: i32 = play_clientbound::START_CONFIGURATION;
const NATIVE_LOGIN: i32 = play_clientbound::LOGIN;
const NATIVE_RESPAWN: i32 = play_clientbound::RESPAWN;
const NATIVE_ADD_ENTITY: i32 = play_clientbound::ADD_ENTITY;
const NATIVE_REMOVE_ENTITIES: i32 = play_clientbound::REMOVE_ENTITIES;
const ADD_ENTITY_UUID_BYTES: usize = 16;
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

    #[must_use]
    pub fn route(source: Schema, target: Schema) -> Option<Vec<Self>> {
        let route: Vec<Schema> = Schema::all()
            .rev()
            .filter(|schema| target <= *schema && *schema <= source)
            .collect();
        let hops = route
            .windows(2)
            .map(|pair| match pair {
                [newer, older] => Self::new(*newer, *older),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        (!hops.is_empty()).then_some(hops)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transitions {
    pub(crate) configuration: i32,
    pub(crate) game: i32,
    pub(crate) reconfiguration: i32,
    pub(crate) login: Option<i32>,
    pub(crate) respawn: Option<i32>,
    pub(crate) add_entity: Option<i32>,
    pub(crate) remove_entities: Option<i32>,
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
                respawn: Some(id(ConnectionState::Game, NATIVE_RESPAWN)?),
                add_entity: Some(id(ConnectionState::Game, NATIVE_ADD_ENTITY)?),
                remove_entities: Some(id(ConnectionState::Game, NATIVE_REMOVE_ENTITIES)?),
            },
            PacketSide::Serverbound => Self {
                configuration: id(ConnectionState::Login, NATIVE_LOGIN_ACKNOWLEDGED)?,
                game: id(
                    ConnectionState::Configuration,
                    NATIVE_FINISH_CONFIGURATION_ACKNOWLEDGED,
                )?,
                reconfiguration: id(ConnectionState::Game, NATIVE_CONFIGURATION_ACKNOWLEDGED)?,
                login: None,
                respawn: None,
                add_entity: None,
                remove_entities: None,
            },
        })
    }

    fn next(self, phase: Phase, id: i32) -> Phase {
        match phase {
            Phase::Login if id == self.configuration => Phase::Configuration,
            Phase::Configuration if id == self.game => Phase::Game,
            Phase::Game if id == self.reconfiguration => Phase::Configuration,
            phase => phase,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Passage {
    Phase(Phase),
    Level { player: Option<i32>, level: String },
    LeavesGame,
}

impl Passage {
    #[must_use]
    pub fn ends_level(&self) -> bool {
        !matches!(self, Self::Phase(_))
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
    pub(crate) fn enter(&mut self, dimension_type: i32) {
        let id = usize::try_from(dimension_type).ok();
        self.level_min_y = id.and_then(|id| self.min_y.get(id).copied().flatten());
        self.level_height = id.and_then(|id| self.height.get(id).copied().flatten());
    }

    pub fn enter_login(&mut self, body: &[u8]) -> Result<(), TranslateError> {
        self.enter_respawn(split_login(body)?.spawn_info)
    }

    pub fn enter_respawn(&mut self, mut body: &[u8]) -> Result<(), TranslateError> {
        self.enter(SpawnInfo::read(&mut body)?.dimension_type);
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegistryHold {
    Held,
    InVersion,
    Absent,
}

#[derive(Clone, Debug)]
pub struct SessionState {
    pub hashed_seed: Option<i64>,
    pub entity_cap: usize,
    pub source_down: Transitions,
    pub target_down: Transitions,
    pub target_up: Transitions,
    pub phase: Phase,
    pub dimensions: Dimensions,
    pub player: Option<i32>,
    pub level: Option<String>,
    pub entities: HashMap<i32, u32>,
    pub reader_facts: Tracked<ReaderFacts>,
    pub scratch: Vec<u8>,
    pub writer_facts: Tracked<WriterFacts>,
    pub synced_registries: HashMap<i32, HashSet<String>>,
    pub edits: Edits,
    pub inbound_bodies: BytesMut,
    pub counters: Counters,
}

impl SessionState {
    #[must_use]
    pub fn new(settings: Settings, source: Schema, target: Schema) -> Option<Self> {
        Some(Self {
            hashed_seed: settings.hashed_seed,
            entity_cap: settings.entity_cap,
            source_down: Transitions::new(source, PacketSide::Clientbound)?,
            target_down: Transitions::new(target, PacketSide::Clientbound)?,
            target_up: Transitions::new(target, PacketSide::Serverbound)?,
            phase: Phase::Login,
            dimensions: Dimensions::default(),
            player: None,
            level: None,
            entities: HashMap::new(),
            reader_facts: Tracked::default(),
            scratch: Vec::new(),
            writer_facts: Tracked::default(),
            synced_registries: HashMap::new(),
            edits: Edits::default(),
            inbound_bodies: BytesMut::new(),
            counters: Counters::default(),
        })
    }

    pub fn release_large_scratch(&mut self, max_capacity: usize) {
        if self.scratch.capacity() > max_capacity {
            self.scratch = Vec::new();
        }
        self.edits.release_large(max_capacity);
        if self.inbound_bodies.is_empty() && self.inbound_bodies.capacity() > max_capacity {
            self.inbound_bodies = BytesMut::new();
        }
    }

    pub fn track_entities(
        &mut self,
        phase: Phase,
        id: i32,
        body: &[u8],
    ) -> Result<(), TranslateError> {
        if phase != Phase::Game {
            return Ok(());
        }
        if self.source_down.add_entity == Some(id) {
            self.track_entity(body)
        } else if self.source_down.remove_entities == Some(id) {
            self.untrack_entities(body)
        } else {
            Ok(())
        }
    }

    fn track_entity(&mut self, body: &[u8]) -> Result<(), TranslateError> {
        let mut input = body;
        let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        input = input.get(ADD_ENTITY_UUID_BYTES..).ok_or(MALFORMED)?;
        let kind = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        let kind = u32::try_from(kind).map_err(|_| MALFORMED)?;
        if self.entities.contains_key(&entity) || self.entities.len() < self.entity_cap {
            self.entities.insert(entity, kind);
        } else {
            self.counters.entity_cap_reached = self.counters.entity_cap_reached.saturating_add(1);
        }
        Ok(())
    }

    fn untrack_entities(&mut self, body: &[u8]) -> Result<(), TranslateError> {
        let mut input = body;
        let count = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
        for _ in 0..count {
            let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
            self.entities.remove(&entity);
        }
        Ok(())
    }

    pub fn passage(
        &self,
        side: Transitions,
        id: i32,
        body: &[u8],
    ) -> Result<Passage, TranslateError> {
        let next = side.next(self.phase, id);
        if self.phase != Phase::Game {
            return Ok(Passage::Phase(next));
        }
        if next != Phase::Game {
            return Ok(Passage::LeavesGame);
        }
        if side.login == Some(id) {
            let player = i32::decode(&mut &*body).map_err(|_| MALFORMED)?;
            let info = SpawnInfo::read(&mut split_login(body)?.spawn_info)?;
            return Ok(Passage::Level {
                player: Some(player),
                level: info.level.to_owned(),
            });
        }
        if side.respawn == Some(id) {
            let info = SpawnInfo::read(&mut &*body)?;
            if self.level.as_deref() != Some(info.level) {
                return Ok(Passage::Level {
                    player: self.player,
                    level: info.level.to_owned(),
                });
            }
        }
        Ok(Passage::Phase(next))
    }

    pub fn pass(&mut self, passage: Passage) {
        match passage {
            Passage::Phase(next) => self.phase = next,
            Passage::Level { player, level } => {
                self.entities.clear();
                self.player = player;
                self.level = Some(level);
            }
            Passage::LeavesGame => {
                self.entities.clear();
                self.player = None;
                self.level = None;
                self.phase = Phase::Configuration;
            }
        }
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
