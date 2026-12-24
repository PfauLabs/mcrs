use std::borrow::Cow;

use bytes::BytesMut;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol::{Result, VarInt, write_record};
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityData;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry};
use mcrs_minecraft_protocol_field::entity_data_index::{
    HEALTH, MOB_FLAG_LEFT_HANDED, MOB_FLAG_NO_AI, MOB_FLAGS, POSE,
};

use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_numeric::{OnEqual, SortKey, SortedVec};
use mcrs_minecraft_protocol_field::entity::MobLooks;
use mcrs_minecraft_replication::{EntryState, MobState, ReportedEntry};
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
pub(crate) enum KindEntries {
    Living(LivingEntries),
    Item(WireStack),
    FallingBlock(BlockPos),
    Custom,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entries {
    kind: KindEntries,
    looks: Vec<MetadataEntry<'static>>,
    components: SortedVec<ReportedEntry, ByIndex>,
}

#[derive(Debug)]
struct Shown<'a> {
    entry: Cow<'a, MetadataEntry<'static>>,
    at_default: bool,
    restart: bool,
}

impl<'a> Shown<'a> {
    fn own(entry: Cow<'a, MetadataEntry<'static>>) -> Self {
        Self {
            entry,
            at_default: false,
            restart: false,
        }
    }

    fn component(reported: &'a ReportedEntry) -> Self {
        Self {
            entry: Cow::Borrowed(&reported.entry),
            at_default: reported.state != EntryState::Set,
            restart: reported.restart,
        }
    }
}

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

    pub(crate) fn contains(self, index: u8) -> bool {
        let (word, bit) = Self::slot(index);
        self.0.get(word).is_some_and(|word| word & bit != 0)
    }

    fn slot(index: u8) -> (usize, u64) {
        (usize::from(index / 64), 1 << (index % 64))
    }
}

impl SortKey<'_, ReportedEntry> for ByIndex {
    type Key = u8;

    fn key(reported: &ReportedEntry) -> u8 {
        reported.entry.index
    }
}

impl KindEntries {
    fn shown(&self) -> Vec<Shown<'static>> {
        match self {
            Self::Living(living) => vec![
                Shown {
                    at_default: !living.dying,
                    ..Shown::own(Cow::Owned(pose_entry(living.dying)))
                },
                Shown::own(Cow::Owned(health_entry(living.health))),
            ],
            Self::Item(stack) => vec![Shown::own(Cow::Owned(item_entry(stack)))],
            Self::FallingBlock(start) => vec![Shown {
                at_default: *start == NO_START,
                ..Shown::own(Cow::Owned(start_entry(*start)))
            }],
            Self::Custom => Vec::new(),
        }
    }
}

impl Entries {
    pub(crate) fn of_kind(kind: KindEntries) -> Self {
        Self {
            kind,
            looks: Vec::new(),
            components: SortedVec::new(),
        }
    }

    pub(crate) fn of_mob(living: LivingEntries, looks: &MobLooks) -> Self {
        let flags = if looks.no_ai { MOB_FLAG_NO_AI } else { 0 }
            | if looks.left_handed {
                MOB_FLAG_LEFT_HANDED
            } else {
                0
            };
        let flags = (flags != 0).then_some(MetadataEntry {
            index: MOB_FLAGS,
            value: MetaDataValue::Byte(flags),
        });
        Self {
            looks: flags
                .into_iter()
                .chain(looks.type_entries.iter().cloned())
                .collect(),
            ..Self::of_kind(KindEntries::Living(living))
        }
    }

    fn merge(&mut self, reported: &[ReportedEntry]) {
        for entry in reported {
            self.components.insert(entry.clone(), OnEqual::Replace);
        }
    }

    fn shown(&self) -> Vec<Shown<'_>> {
        let mut shown = self.kind.shown();
        shown.extend(
            self.looks
                .iter()
                .map(|entry| Shown::own(Cow::Borrowed(entry))),
        );
        for reported in &self.components {
            let component = Shown::component(reported);
            let own = shown
                .iter_mut()
                .find(|own| own.entry.index == reported.entry.index);
            match own {
                None => shown.push(component),
                Some(_) if reported.state == EntryState::Removed => {}
                Some(own) => {
                    *own = Shown {
                        at_default: own.at_default && component.at_default,
                        ..component
                    }
                }
            }
        }
        shown.sort_unstable_by_key(|shown| shown.entry.index);
        shown
    }

    fn at_spawn(&self) -> Vec<MetadataEntry<'static>> {
        self.shown()
            .into_iter()
            .filter(|shown| !shown.at_default)
            .map(|shown| shown.entry.into_owned())
            .collect()
    }

    fn changed_from(&self, sent: &Self, restarting: EntryIndices) -> Vec<MetadataEntry<'static>> {
        let sent = sent.shown();
        self.shown()
            .into_iter()
            .filter(|now| {
                restarting.contains(now.entry.index)
                    || sent
                        .iter()
                        .find(|sent| sent.entry.index == now.entry.index)
                        .map_or(!now.at_default, |sent| sent.entry != now.entry)
            })
            .map(|now| now.entry.into_owned())
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SyncedEntries {
    now: Entries,
    sent: Entries,
    pending_restarts: EntryIndices,
    components_unsent: bool,
}

impl SyncedEntries {
    pub(crate) fn new(mut now: Entries, components: &[ReportedEntry]) -> Self {
        now.merge(components);
        Self {
            sent: now.clone(),
            now,
            pending_restarts: EntryIndices::default(),
            components_unsent: false,
        }
    }

    pub(crate) fn record_state(&mut self, state: &MobState) {
        if let KindEntries::Living(living) = &mut self.now.kind {
            *living = LivingEntries::of(state);
        }
    }

    pub(crate) fn record_stack(&mut self, stack: WireStack) {
        if let KindEntries::Item(item) = &mut self.now.kind {
            *item = stack;
        }
    }

    pub(crate) fn record_components(&mut self, components: &[ReportedEntry]) {
        self.now.merge(components);
        self.components_unsent = true;
        for reported in components {
            if reported.restart {
                self.pending_restarts.insert(reported.entry.index);
            }
        }
    }

    pub(crate) fn drop_pending_restarts(&mut self) {
        self.pending_restarts = EntryIndices::default();
    }

    fn touched(&self) -> bool {
        self.components_unsent || self.now.kind != self.sent.kind
    }

    pub(crate) fn unsent(&self) -> Vec<MetadataEntry<'static>> {
        if self.touched() {
            self.now.changed_from(&self.sent, self.pending_restarts)
        } else {
            Vec::new()
        }
    }

    pub(crate) fn mark_sent(&mut self) {
        if !self.touched() {
            return;
        }
        self.sent.kind.clone_from(&self.now.kind);
        if self.components_unsent {
            self.sent.components = self.now.components.clone();
            self.components_unsent = false;
        }
        self.drop_pending_restarts();
    }

    pub(crate) fn at_spawn(&self) -> Vec<MetadataEntry<'static>> {
        self.sent.at_spawn()
    }

    pub(crate) fn resent(&self) -> Vec<MetadataEntry<'static>> {
        self.sent
            .shown()
            .into_iter()
            .filter(|shown| !shown.restart)
            .map(|shown| shown.entry.into_owned())
            .collect()
    }
}

fn pose_entry(dying: bool) -> MetadataEntry<'static> {
    MetadataEntry {
        index: POSE,
        value: MetaDataValue::Pose(if dying { Pose::Dying } else { Pose::Standing }),
    }
}

fn health_entry(health: f32) -> MetadataEntry<'static> {
    MetadataEntry {
        index: HEALTH,
        value: MetaDataValue::Float(health),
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

pub(crate) fn write_entries(
    id: VarInt,
    entries: Vec<MetadataEntry<'static>>,
    bytes: &mut BytesMut,
) -> Result<()> {
    if entries.is_empty() {
        return Ok(());
    }
    write_record(
        bytes,
        &ClientboundSetEntityData {
            entity_id: id,
            metadata: Metadata(entries),
        },
    )
}
