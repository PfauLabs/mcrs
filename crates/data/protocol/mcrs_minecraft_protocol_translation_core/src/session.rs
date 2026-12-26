use alloc::string::String;
use alloc::vec::Vec;

use mcrs_minecraft_protocol::bytes::BytesMut;
use mcrs_minecraft_protocol::frame::{Subjects, Translated};
use mcrs_minecraft_protocol::{ConnectionState, Decode, PacketSide};

use crate::facts::{ENTITY_RECORD, ReaderFacts, RegistryFacts, Teleport, Tracked};
use crate::head::{EntityHead, RecentEntities, TrackedEntities, removed_entities};
use crate::plan::Plan;
use crate::records::put_record;
use crate::remap::{Remap, Remaps};
use crate::schema::{Domain, Registry, Schema};
use crate::spawn_info::{SpawnInfo, split_login};
use crate::translate_error::{MALFORMED, TranslateError};
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::{
    configuration_clientbound, login_clientbound, play_clientbound,
};
use mcrs_minecraft_protocol_serverbound::packet_ids::v778::{
    configuration_serverbound, login_serverbound, play_serverbound,
};

const DEFAULT_ENTITY_CAP: usize = 4096;

const NATIVE_LOGIN_FINISHED: i32 = login_clientbound::LOGIN_FINISHED;
const NATIVE_FINISH_CONFIGURATION: i32 = configuration_clientbound::FINISH_CONFIGURATION;
const NATIVE_START_CONFIGURATION: i32 = play_clientbound::START_CONFIGURATION;
const NATIVE_LOGIN: i32 = play_clientbound::LOGIN;
const NATIVE_RESPAWN: i32 = play_clientbound::RESPAWN;
const NATIVE_ADD_ENTITY: i32 = play_clientbound::ADD_ENTITY;
const NATIVE_REMOVE_ENTITIES: i32 = play_clientbound::REMOVE_ENTITIES;
const NATIVE_LOGIN_ACKNOWLEDGED: i32 = login_serverbound::LOGIN_ACKNOWLEDGED;
const NATIVE_FINISH_CONFIGURATION_ACKNOWLEDGED: i32 =
    configuration_serverbound::FINISH_CONFIGURATION;
const NATIVE_CONFIGURATION_ACKNOWLEDGED: i32 = play_serverbound::CONFIGURATION_ACKNOWLEDGED;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    hashed_seed: Option<i64>,
    entity_cap: usize,
    core_pack: CorePack,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CorePack {
    #[default]
    Refused,
    OfClient,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hashed_seed: None,
            entity_cap: DEFAULT_ENTITY_CAP,
            core_pack: CorePack::default(),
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

    #[must_use]
    pub fn with_core_pack(self, core_pack: CorePack) -> Self {
        Self { core_pack, ..self }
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

impl Counters {
    pub fn add(&mut self, other: Self) {
        for (total, count) in [
            (&mut self.translated, other.translated),
            (&mut self.dropped, other.dropped),
            (&mut self.degraded, other.degraded),
            (&mut self.pruned, other.pruned),
            (&mut self.emulated, other.emulated),
            (&mut self.entity_cap_reached, other.entity_cap_reached),
            (&mut self.resynced, other.resynced),
        ] {
            *total = total.saturating_add(count);
        }
    }

    #[must_use]
    pub fn times(self, count: u64) -> Self {
        Self {
            translated: self.translated.saturating_mul(count),
            dropped: self.dropped.saturating_mul(count),
            degraded: self.degraded.saturating_mul(count),
            pruned: self.pruned.saturating_mul(count),
            emulated: self.emulated.saturating_mul(count),
            entity_cap_reached: self.entity_cap_reached.saturating_mul(count),
            resynced: self.resynced.saturating_mul(count),
        }
    }

    #[must_use]
    pub fn since(self, before: &Self) -> Self {
        Self {
            translated: self.translated.saturating_sub(before.translated),
            dropped: self.dropped.saturating_sub(before.dropped),
            degraded: self.degraded.saturating_sub(before.degraded),
            pruned: self.pruned.saturating_sub(before.pruned),
            emulated: self.emulated.saturating_sub(before.emulated),
            entity_cap_reached: self
                .entity_cap_reached
                .saturating_sub(before.entity_cap_reached),
            resynced: self.resynced.saturating_sub(before.resynced),
        }
    }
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
    pub spawned_type: Remap,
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
            spawned_type: Remap::new(
                Schema::native(),
                newer,
                Domain::Registry(Registry::named("minecraft:entity_type")?),
            )
            .ok()?,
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
    pub fn new(schema: Schema, side: PacketSide) -> Option<Self> {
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

    #[must_use]
    pub fn changes_play(&self, id: i32, subjects: Subjects) -> bool {
        let level = [Some(self.reconfiguration), self.login, self.respawn];
        let entities = [self.add_entity, self.remove_entities];
        level.contains(&Some(id)) || subjects == Subjects::Any && entities.contains(&Some(id))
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownScope {
    Version,
    Queue,
    Writer,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegistryHold {
    Held,
    InVersion,
    Absent,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SessionState {
    pub hashed_seed: Option<i64>,
    pub entity_cap: usize,
    pub phase: Phase,
    pub core_pack: CorePack,
    pub level_min_y: Option<i32>,
    pub level_height: Option<i32>,
    pub registries: RegistryFacts,
    pub spectator: Tracked<bool>,
    pub teleport: Tracked<Option<Teleport>>,
    pub player: Option<i32>,
    pub level: Option<String>,
    pub entities: TrackedEntities,
    pub recent: RecentEntities,
    pub subjects: Subjects,
    pub counters: Counters,
}

impl SessionState {
    #[must_use]
    pub fn new(settings: Settings) -> Self {
        Self {
            hashed_seed: settings.hashed_seed,
            entity_cap: settings.entity_cap,
            core_pack: settings.core_pack,
            phase: Phase::Login,
            level_min_y: None,
            level_height: None,
            registries: RegistryFacts::default(),
            spectator: Tracked::default(),
            teleport: Tracked::default(),
            player: None,
            level: None,
            entities: TrackedEntities::default(),
            recent: RecentEntities::default(),
            subjects: Subjects::Any,
            counters: Counters::default(),
        }
    }

    pub fn enter_login(&mut self, body: &[u8]) -> Result<(), TranslateError> {
        self.enter_respawn(split_login(body)?.spawn_info)
    }

    pub fn enter_respawn(&mut self, mut body: &[u8]) -> Result<(), TranslateError> {
        let id = usize::try_from(SpawnInfo::read(&mut body)?.dimension_type).ok();
        let of = |values: &[Option<i32>]| id.and_then(|id| values.get(id).copied().flatten());
        self.level_min_y = of(&self.registries.heights.min_y);
        self.level_height = of(&self.registries.heights.height);
        Ok(())
    }

    pub fn take_reader_facts(&mut self) -> Option<ReaderFacts> {
        let facts = ReaderFacts {
            keys: self.registries.keys.unpublished().cloned(),
            spectator: self.spectator.unpublished().copied(),
            teleport: self.teleport.unpublished().copied(),
        };
        (facts != ReaderFacts::default()).then_some(facts)
    }

    pub fn read_reader_facts(&mut self, facts: ReaderFacts) {
        let ReaderFacts {
            keys,
            spectator,
            teleport,
        } = facts;
        self.registries.keys.receive(keys);
        self.spectator.receive(spectator);
        self.teleport.receive(teleport);
    }

    pub fn track_entities(
        &mut self,
        source: Transitions,
        phase: Phase,
        id: i32,
        body: &[u8],
    ) -> Result<(), TranslateError> {
        if phase != Phase::Game || self.subjects == Subjects::Players {
            return Ok(());
        }
        if source.add_entity == Some(id) {
            self.track_entity(body)
        } else if source.remove_entities == Some(id) {
            self.untrack_entities(body)
        } else {
            Ok(())
        }
    }

    pub fn track_entity(&mut self, body: &[u8]) -> Result<(), TranslateError> {
        let EntityHead { entity, kind, .. } = EntityHead::read(body)?;
        if self.entities.contains(entity) || self.entities.len() < self.entity_cap {
            self.entities.insert(entity, kind);
        } else {
            self.counters.entity_cap_reached = self.counters.entity_cap_reached.saturating_add(1);
        }
        Ok(())
    }

    pub fn introduce(
        &mut self,
        source: Transitions,
        phase: Phase,
        id: i32,
        body: &[u8],
        records: &mut BytesMut,
    ) -> Result<(), TranslateError> {
        if phase != Phase::Game || source.add_entity != Some(id) {
            return Ok(());
        }
        let head = EntityHead::read(body)?;
        let length = body.len().saturating_sub(head.rest.len());
        self.recent.add(&head);
        put_record(records, ENTITY_RECORD, body.get(..length).ok_or(MALFORMED)?)
    }

    fn untrack_entities(&mut self, body: &[u8]) -> Result<(), TranslateError> {
        for entity in removed_entities(body)? {
            self.entities.remove(entity);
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
        let synced = &mut self.registries.synced;
        let is_noted = synced
            .get(&target.protocol())
            .is_some_and(|names| names.contains(registry));
        if !is_noted {
            synced
                .own()
                .entry(target.protocol())
                .or_default()
                .insert(registry.to_owned());
        }
    }

    #[must_use]
    pub fn registry_hold(&self, target: Schema, registry: &str) -> RegistryHold {
        let synced = self
            .registries
            .synced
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
