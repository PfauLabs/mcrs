use core::fmt;

use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::PacketSide;

use crate::data::DOMAIN_LENS;
use crate::data::FLOWING_FLUIDS;
use crate::data::NATIVE;
use crate::data::OLDER_ONLY_SOUNDS;
use crate::data::REGISTRY_NAMES;
use crate::data::SCHEMA_COUNT;
use crate::data::SCHEMA_ROWS;
use crate::data::SOURCE_ONLY_SOUNDS;
use crate::data::SchemaRow;
use crate::data::SourceOnlySound;
use crate::data::{EMPTY_SOUND, FALLING_BLOCK};

#[derive(Clone, Copy)]
pub struct Schema(&'static SchemaRow);

impl Schema {
    #[must_use]
    pub const fn of(protocol: i32) -> Option<Self> {
        let mut rows: &'static [SchemaRow] = &SCHEMA_ROWS;
        while let [row, rest @ ..] = rows {
            if row.protocol == protocol {
                return Some(Self(row));
            }
            rows = rest;
        }
        None
    }

    #[must_use]
    pub fn native() -> Self {
        Self(&SCHEMA_ROWS[NATIVE])
    }

    pub fn all() -> impl ExactSizeIterator<Item = Self> + DoubleEndedIterator {
        SCHEMA_ROWS.iter().map(Self)
    }

    #[must_use]
    pub fn protocol(self) -> i32 {
        self.0.protocol
    }

    #[must_use]
    pub fn domain_len(self, domain: Domain) -> Option<u32> {
        domain.lens()?.get(self.index()).copied().flatten()
    }

    #[must_use]
    pub(crate) fn holds_static_registry(self, name: &str) -> bool {
        Registry::named(name)
            .is_some_and(|registry| self.domain_len(Domain::Registry(registry)).is_some())
    }

    #[must_use]
    pub fn has_data_registry(self, name: &str) -> bool {
        self.0
            .data_registries
            .is_some_and(|names| names.binary_search(&name).is_ok())
    }

    #[must_use]
    pub fn releases(self) -> &'static [&'static str] {
        self.0.releases
    }

    #[must_use]
    pub fn adds_core_entry(self, registry: &str, name: &str) -> bool {
        self.0.added_entries.contains(&(registry, name))
    }

    #[must_use]
    pub fn empty_sound(self) -> Option<u32> {
        EMPTY_SOUND.get(self.index()).copied().flatten()
    }

    #[must_use]
    pub fn falling_block(self) -> Option<u32> {
        FALLING_BLOCK.get(self.index()).copied().flatten()
    }

    #[must_use]
    pub fn has_flowing_fluids(self) -> bool {
        FLOWING_FLUIDS
            .iter()
            .any(|fluid| fluid.schema == self.index())
    }

    #[must_use]
    pub fn flowing_fluid(self, still: u32) -> Option<u32> {
        FLOWING_FLUIDS
            .iter()
            .find(|fluid| fluid.schema == self.index() && fluid.still == still)
            .map(|fluid| fluid.flowing)
    }

    #[must_use]
    pub(crate) fn source_only_sound(self, id: u32) -> Option<&'static str> {
        self.sound_key(&SOURCE_ONLY_SOUNDS, id)
    }

    #[must_use]
    pub(crate) fn older_only_sound(self, id: u32) -> Option<&'static str> {
        self.sound_key(&OLDER_ONLY_SOUNDS, id)
    }

    fn sound_key(self, sounds: &'static [SourceOnlySound], id: u32) -> Option<&'static str> {
        let at = sounds
            .binary_search_by_key(&(self.index(), id), |sound| (sound.from, sound.id))
            .ok()?;
        sounds.get(at).map(|sound| sound.key)
    }

    pub(crate) fn index(self) -> usize {
        self.0.index
    }
}

impl PartialEq for Schema {
    fn eq(&self, other: &Self) -> bool {
        self.0.index == other.0.index
    }
}

impl Eq for Schema {}

impl PartialOrd for Schema {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Schema {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.0.index.cmp(&other.0.index)
    }
}

impl core::hash::Hash for Schema {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.0.index.hash(state);
    }
}

impl fmt::Debug for Schema {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Schema({})", self.0.protocol)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Registry {
    index: usize,
    name: &'static str,
}

impl Registry {
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        let index = REGISTRY_NAMES.binary_search(&name).ok()?;
        let name = REGISTRY_NAMES.get(index)?;
        Some(Self { index, name })
    }

    pub fn all() -> impl ExactSizeIterator<Item = Self> {
        REGISTRY_NAMES
            .iter()
            .enumerate()
            .map(|(index, name)| Self { index, name })
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        self.name
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Domain {
    Registry(Registry),
    BlockState,
    Packets(ConnectionState, PacketSide),
}

impl Domain {
    pub(crate) fn index(self) -> Option<usize> {
        let base = REGISTRY_NAMES.len();
        let packets = |offset: usize| base.checked_add(1)?.checked_add(offset);
        match self {
            Self::Registry(registry) => Some(registry.index),
            Self::BlockState => Some(base),
            Self::Packets(state, side) => packets(packet_table(state, side)?),
        }
    }

    pub(crate) fn lens(self) -> Option<&'static [Option<u32>; SCHEMA_COUNT]> {
        DOMAIN_LENS.get(self.index()?)
    }
}

fn packet_table(state: ConnectionState, side: PacketSide) -> Option<usize> {
    match (state, side) {
        (ConnectionState::Handshaking, PacketSide::Serverbound) => Some(0),
        (ConnectionState::Handshaking, PacketSide::Clientbound) => None,
        (ConnectionState::Status, PacketSide::Clientbound) => Some(1),
        (ConnectionState::Status, PacketSide::Serverbound) => Some(2),
        (ConnectionState::Login, PacketSide::Clientbound) => Some(3),
        (ConnectionState::Login, PacketSide::Serverbound) => Some(4),
        (ConnectionState::Configuration, PacketSide::Clientbound) => Some(5),
        (ConnectionState::Configuration, PacketSide::Serverbound) => Some(6),
        (ConnectionState::Game, PacketSide::Clientbound) => Some(7),
        (ConnectionState::Game, PacketSide::Serverbound) => Some(8),
    }
}
