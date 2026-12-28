use bytes::{Bytes, BytesMut};
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol::{Result, VarInt, write_record};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityData;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry};
use mcrs_minecraft_protocol_field::entity_data_index::{
    MOB_FLAG_LEFT_HANDED, MOB_FLAG_NO_AI, MOB_FLAGS,
};

use crate::subject_attributes::SubjectAttributes;
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_numeric::{OnEqual, SortKey, SortedVec};
use mcrs_minecraft_protocol_field::entity::MobLooks;
use mcrs_minecraft_replication::{MobState, ReportedEntry, health_entry, pose_entry};
use mcrs_voxel::BlockPos;

const ITEM_STACK: u8 = 8;

const FALLING_BLOCK_START: u8 = 8;

const NO_START: BlockPos = BlockPos::new(0, 0, 0);

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Listed {
    entries: SortedVec<MetadataEntry<'static>, ByIndex>,
    defaults: EntryIndices,
}

impl Listed {
    pub(crate) fn record(&mut self, state: &MobState, table_indices: EntryIndices) {
        let dying = state.dying.then(|| pose_entry(Pose::Dying));
        for entry in dying.into_iter().chain([health_entry(state.health)]) {
            if !table_indices.contains(entry.index) {
                self.entries.insert(entry, OnEqual::Replace);
            }
        }
    }

    fn merge(&mut self, reported: &[ReportedEntry]) {
        for ReportedEntry {
            entry,
            restart,
            at_default,
        } in reported
        {
            if *at_default && !restart && self.entries.find(&entry.index).is_none() {
                continue;
            }
            if *at_default {
                self.defaults.insert(entry.index);
            } else {
                self.defaults.remove(entry.index);
            }
            self.entries.insert(entry.clone(), OnEqual::Replace);
        }
    }

    fn assign_from(&mut self, source: &Self) {
        self.entries.clone_from(&source.entries);
        self.defaults = source.defaults;
    }

    fn at_spawn(&self) -> Vec<MetadataEntry<'static>> {
        self.entries
            .iter()
            .filter(|entry| !self.defaults.contains(entry.index))
            .cloned()
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Entries {
    Living(Listed),
    Item(WireStack),
    FallingBlock(BlockPos),
    Custom(Listed),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ByIndex;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct EntryIndices([u64; 4]);

impl EntryIndices {
    pub(crate) fn insert(&mut self, index: u8) {
        let (word, bit) = Self::slot(index);
        if let Some(word) = self.0.get_mut(word) {
            *word |= bit;
        }
    }

    pub(crate) fn remove(&mut self, index: u8) {
        let (word, bit) = Self::slot(index);
        if let Some(word) = self.0.get_mut(word) {
            *word &= !bit;
        }
    }

    pub(crate) fn contains(self, index: u8) -> bool {
        let (word, bit) = Self::slot(index);
        self.0.get(word).is_some_and(|word| word & bit != 0)
    }

    pub(crate) fn is_empty(self) -> bool {
        self == Self::default()
    }

    fn slot(index: u8) -> (usize, u64) {
        (usize::from(index / 64), 1 << (index % 64))
    }
}

impl SortKey<'_, MetadataEntry<'static>> for ByIndex {
    type Key = u8;

    fn key(entry: &MetadataEntry<'static>) -> u8 {
        entry.index
    }
}

impl Entries {
    pub(crate) fn living(state: &MobState, looks: &MobLooks, reported: &[ReportedEntry]) -> Self {
        let mut listed = Listed::default();
        listed.record(state, EntryIndices::default());
        let flags = if looks.no_ai { MOB_FLAG_NO_AI } else { 0 }
            | if looks.left_handed {
                MOB_FLAG_LEFT_HANDED
            } else {
                0
            };
        if flags != 0 {
            let entry = MetadataEntry {
                index: MOB_FLAGS,
                value: MetaDataValue::Byte(flags),
            };
            listed.entries.insert(entry, OnEqual::Replace);
        }
        for entry in &looks.type_entries {
            listed.entries.insert(entry.clone(), OnEqual::Replace);
        }
        listed.merge(reported);
        Self::Living(listed)
    }

    pub(crate) fn custom(reported: &[ReportedEntry]) -> Self {
        let mut listed = Listed::default();
        listed.merge(reported);
        Self::Custom(listed)
    }

    pub(crate) fn assign_from(&mut self, source: &Self) {
        match (self, source) {
            (Self::Living(this), Self::Living(source))
            | (Self::Custom(this), Self::Custom(source)) => this.assign_from(source),
            (this, source) => this.clone_from(source),
        }
    }

    pub(crate) fn merge(&mut self, reported: &[ReportedEntry]) {
        match self {
            Self::Living(listed) | Self::Custom(listed) => listed.merge(reported),
            Self::Item(_) | Self::FallingBlock(_) => {}
        }
    }

    pub(crate) fn all(&self) -> Vec<MetadataEntry<'static>> {
        match self {
            Self::Living(listed) | Self::Custom(listed) => listed.entries.to_vec(),
            Self::Item(stack) => vec![item_entry(stack)],
            Self::FallingBlock(start) => vec![start_entry(*start)],
        }
    }

    pub(crate) fn changed_from(
        &self,
        sent: &Self,
        restarting: EntryIndices,
    ) -> Vec<MetadataEntry<'static>> {
        match (self, sent) {
            (Self::Living(now), Self::Living(sent)) | (Self::Custom(now), Self::Custom(sent)) => {
                now.entries
                    .iter()
                    .filter(|entry| {
                        restarting.contains(entry.index) || !sent.entries.contains(entry)
                    })
                    .cloned()
                    .collect()
            }
            _ => self.all(),
        }
    }
}

fn item_entry(stack: &WireStack) -> MetadataEntry<'static> {
    MetadataEntry {
        index: ITEM_STACK,
        value: MetaDataValue::Slot(stack.clone()),
    }
}

fn start_entry(start: BlockPos) -> MetadataEntry<'static> {
    MetadataEntry {
        index: FALLING_BLOCK_START,
        value: MetaDataValue::BlockPos(start),
    }
}

pub(crate) fn spawn_extras(
    id: VarInt,
    entries: &Entries,
    attributes: &SubjectAttributes,
) -> Result<Bytes> {
    let metadata = match entries {
        Entries::Living(listed) | Entries::Custom(listed) => listed.at_spawn(),
        Entries::FallingBlock(NO_START) => Vec::new(),
        Entries::Item(_) | Entries::FallingBlock(_) => entries.all(),
    };
    let mut bytes = BytesMut::new();
    if !metadata.is_empty() {
        write_record(
            &mut bytes,
            &ClientboundSetEntityData {
                entity_id: id,
                metadata: Metadata(metadata),
            },
        )?;
    }
    attributes.write_spawn(id, &mut bytes)?;
    Ok(bytes.freeze())
}
