use alloc::vec::Vec;
use core::mem;
use core::ops::Range;

use mcrs_minecraft_core::Look;
use mcrs_minecraft_protocol_translation_core::{Fingerprint, TranslateError};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct NpcPose {
    pub(crate) position: [f64; 3],
    pub(crate) pitch: u8,
    pub(crate) yaw: u8,
    pub(crate) head_yaw: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Entries(Vec<u8>);

const ENTRY_LENGTH_BYTES: usize = 4;

impl Entries {
    pub(crate) fn iter(&self) -> impl Iterator<Item = &[u8]> {
        let mut rest = self.0.as_slice();
        core::iter::from_fn(move || {
            let (entry, tail) = split_entry(rest)?;
            rest = tail;
            Some(entry)
        })
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn place(&self, key: Option<&u8>) -> Option<Range<usize>> {
        let mut start = 0usize;
        for kept in self.iter() {
            let end = start.saturating_add(ENTRY_LENGTH_BYTES + kept.len());
            if kept.first() == key {
                return Some(start..end);
            }
            start = end;
        }
        None
    }

    pub(crate) fn set(&mut self, entry: &[u8]) -> Result<(), TranslateError> {
        let length = u32::try_from(entry.len()).map_err(|_| TranslateError::Internal)?;
        let length = length.to_be_bytes();
        if let Some(place) = self.place(entry.first()) {
            self.0.splice(place, length.iter().chain(entry).copied());
            return Ok(());
        }
        self.0.reserve_exact(length.len() + entry.len());
        self.0.extend_from_slice(&length);
        self.0.extend_from_slice(entry);
        Ok(())
    }
}

fn split_entry(entries: &[u8]) -> Option<(&[u8], &[u8])> {
    let (length, rest) = entries.split_first_chunk::<ENTRY_LENGTH_BYTES>()?;
    rest.split_at_checked(usize::try_from(u32::from_be_bytes(*length)).ok()?)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Skin {
    Due(Vec<u8>),
    Shown(Fingerprint),
}

impl Skin {
    pub(crate) fn is(&self, properties: &[u8]) -> bool {
        match self {
            Self::Due(due) => due == properties,
            Self::Shown(shown) => *shown == Fingerprint::of(properties),
        }
    }

    pub(crate) fn show(&mut self) -> Vec<u8> {
        let shown = match self {
            Self::Due(due) => Fingerprint::of(due),
            Self::Shown(_) => return Vec::new(),
        };
        match mem::replace(self, Self::Shown(shown)) {
            Self::Due(due) => due,
            Self::Shown(_) => Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Npc {
    pub(crate) entity: i32,
    pub(crate) uuid: u128,
    pub(crate) data: i32,
    pub(crate) velocity: [i16; 3],
    pub(crate) pose: NpcPose,
    pub(crate) skin: Skin,
    pub(crate) spawned: bool,
    pub(crate) values: Entries,
    pub(crate) equipment: Entries,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NpcHold {
    pub(crate) entity: i32,
    pub(crate) records: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Npcs {
    pub(crate) list: Vec<Npc>,
    pub(crate) hold: Option<NpcHold>,
    pub(crate) bundle_open: bool,
    pub(crate) team_sent: bool,
}

impl Npcs {
    pub(crate) fn get(&self, entity: i32) -> Option<&Npc> {
        self.list.iter().find(|npc| npc.entity == entity)
    }

    pub(crate) fn get_mut(&mut self, entity: i32) -> Option<&mut Npc> {
        self.list.iter_mut().find(|npc| npc.entity == entity)
    }

    pub(crate) fn forget(&mut self, entity: i32) -> Option<Npc> {
        self.list.extract_if(.., |npc| npc.entity == entity).next()
    }

    pub(crate) fn end_level(&mut self) -> Vec<u128> {
        let uuids = self.list.drain(..).map(|npc| npc.uuid).collect();
        self.hold = None;
        self.bundle_open = false;
        self.team_sent = false;
        uuids
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub(crate) player_rotation: Look,
    pub(crate) npcs: Npcs,
}

impl State {
    pub fn leave_game(&mut self) {
        self.player_rotation = Look::default();
    }
}
