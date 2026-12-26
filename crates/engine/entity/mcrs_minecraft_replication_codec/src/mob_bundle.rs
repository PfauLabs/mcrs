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
use mcrs_minecraft_replication::{MobState, ReportedEntry, health_entry, pose_entry, record};
use mcrs_voxel::BlockPos;

const ITEM_STACK: u8 = 8;

const FALLING_BLOCK_START: u8 = 8;

const NO_START: BlockPos = BlockPos::new(0, 0, 0);

#[derive(Clone, Copy, Debug)]
pub(crate) struct LivingEntries {
    pub(crate) health: f32,
    pub(crate) dying: bool,
}

impl LivingEntries {
    pub(crate) fn of(state: &MobState) -> Self {
        Self {
            health: state.health,
            dying: state.dying,
        }
    }
}

impl PartialEq for LivingEntries {
    fn eq(&self, other: &Self) -> bool {
        self.health.to_bits() == other.health.to_bits() && self.dying == other.dying
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Entries {
    Living(LivingEntries, ReportedEntries),
    Item(WireStack),
    FallingBlock(BlockPos),
    Custom(ReportedEntries),
}

pub(crate) type ReportedEntries = SortedVec<MetadataEntry<'static>, ByIndex>;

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
    pub(crate) fn custom(entries: &[ReportedEntry]) -> Self {
        let mut custom = Self::Custom(SortedVec::from(Vec::with_capacity(entries.len())));
        custom.merge(entries);
        custom
    }

    pub(crate) fn living(state: &MobState, entries: &[ReportedEntry]) -> Self {
        let reported = SortedVec::from(Vec::with_capacity(entries.len()));
        let mut living = Self::Living(LivingEntries::of(state), reported);
        living.merge(entries);
        living
    }

    pub(crate) fn merge(&mut self, entries: &[ReportedEntry]) {
        let (Self::Living(_, held) | Self::Custom(held)) = self else {
            return;
        };
        for reported in entries {
            held.insert(reported.entry.clone(), OnEqual::Replace);
        }
    }

    pub(crate) fn all(&self) -> Vec<MetadataEntry<'static>> {
        match self {
            Self::Living(living, reported) => {
                let mut entries = Vec::new();
                if living.dying {
                    entries.push(pose_entry(Pose::Dying));
                }
                entries.push(health_entry(living.health));
                entries.extend(reported.iter().cloned());
                entries
            }
            Self::Item(stack) => vec![item_entry(stack)],
            Self::FallingBlock(start) => vec![start_entry(*start)],
            Self::Custom(entries) => entries.to_vec(),
        }
    }

    pub(crate) fn changed_from(
        &self,
        sent: &Self,
        restarting: EntryIndices,
    ) -> Vec<MetadataEntry<'static>> {
        match (self, sent) {
            (Self::Living(now, reported), Self::Living(sent, sent_reported)) => {
                let mut changed = Vec::new();
                if now.dying != sent.dying {
                    changed.push(pose_entry(Pose::Dying));
                }
                if now.health.to_bits() != sent.health.to_bits() {
                    changed.push(health_entry(now.health));
                }
                changed.extend(unsent(reported, sent_reported, restarting));
                changed
            }
            (Self::Custom(now), Self::Custom(sent)) => unsent(now, sent, restarting).collect(),
            _ => self.all(),
        }
    }
}

fn unsent(
    now: &ReportedEntries,
    sent: &ReportedEntries,
    restarting: EntryIndices,
) -> impl Iterator<Item = MetadataEntry<'static>> {
    now.iter()
        .filter(move |entry| restarting.contains(entry.index) || !sent.contains(entry))
        .cloned()
}

#[must_use]
fn spawn_data(
    looks: &MobLooks,
    living: LivingEntries,
    reported: &ReportedEntries,
) -> Metadata<'static> {
    let mut entries = Vec::with_capacity(3 + looks.type_entries.len() + reported.len());
    if living.dying {
        entries.push(pose_entry(Pose::Dying));
    }
    entries.push(health_entry(living.health));
    let flags = if looks.no_ai { MOB_FLAG_NO_AI } else { 0 }
        | if looks.left_handed {
            MOB_FLAG_LEFT_HANDED
        } else {
            0
        };
    if flags != 0 {
        entries.push(MetadataEntry {
            index: MOB_FLAGS,
            value: MetaDataValue::Byte(flags),
        });
    }
    entries.extend(looks.type_entries.iter().cloned());
    entries.extend(reported.iter().cloned());
    Metadata(entries)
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
    looks: &MobLooks,
    entries: &Entries,
    attributes: &SubjectAttributes,
) -> Result<Bytes> {
    let (living, reported) = match entries {
        Entries::Living(living, reported) => (*living, reported),
        Entries::Item(stack) => {
            return record(&ClientboundSetEntityData {
                entity_id: id,
                metadata: Metadata(vec![item_entry(stack)]),
            });
        }
        Entries::FallingBlock(NO_START) => return Ok(Bytes::new()),
        Entries::FallingBlock(start) => {
            return record(&ClientboundSetEntityData {
                entity_id: id,
                metadata: Metadata(vec![start_entry(*start)]),
            });
        }
        Entries::Custom(entries) if entries.is_empty() => return Ok(Bytes::new()),
        Entries::Custom(entries) => {
            return record(&ClientboundSetEntityData {
                entity_id: id,
                metadata: Metadata(entries.to_vec()),
            });
        }
    };
    let mut bytes = BytesMut::new();
    write_record(
        &mut bytes,
        &ClientboundSetEntityData {
            entity_id: id,
            metadata: spawn_data(looks, living, reported),
        },
    )?;
    attributes.write_spawn(id, &mut bytes)?;
    Ok(bytes.freeze())
}
