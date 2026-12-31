use crate::debug_ledger::DebugLedger;
use crate::delivery::Delivery;
use crate::delta_base::DeltaBase;
use crate::hold_set::HoldSet;
use crate::list_packets::AddProfile;
use crate::mob_trackers::MobTrackers;
use crate::motion::Motion;
use crate::player_input::PlayerInput;
use crate::subject_attributes::SubjectAttributes;
use bytes::{Bytes, BytesMut};
use glam::DVec3;
use mcrs_engine_tile_delta::{
    CrowdTable, EntityChange, EntityEvent, Hold, Part, ReplicationCodec, SubjectEvent, TileDelta,
    ViewerBytes, ViewerId,
};
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_numeric::{Itself, OnEqual, SortedVec};
use mcrs_minecraft_protocol::game::ClientboundBundleDelimiter;
use mcrs_minecraft_protocol::{PacketError, VarInt, write_record};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundAddEntity, ClientboundRemoveEntities,
};
use mcrs_minecraft_protocol_field::LpVec3;
use mcrs_minecraft_replication::{
    EntityDataRecord, EntryBytes, MobReport, MobSignal, PlayerData, PlayerProfile, PlayerSpawn,
    Recipients, ReplicationData, record, wire_id,
};
use std::collections::BTreeMap;
use std::mem;
use uuid::Uuid;

const SIGNALS_OF_AN_ENTITY: usize = 8;

#[derive(Debug, Default)]
pub struct EntityCodec {
    subjects: BTreeMap<EntityId, Subject>,
    owners: BTreeMap<ViewerId, EntityId>,
    holds: HoldSet,
    closed: SortedVec<ViewerId, Itself>,
    tick: u64,
    delimiter: Option<Bytes>,
    delivery: Delivery,
    mobs: MobTrackers,
    debug: DebugLedger,
    moving: Vec<EntityId>,
    restated: Vec<EntityId>,
    unsent: Vec<UnsentEntries>,
    signals: BTreeMap<SignalKey, PendingSignal>,
    next_signal: usize,
    ended_entities: BTreeMap<EntityId, EntityEnds>,
}

#[derive(Clone, Debug)]
struct UnsentEntries {
    subject: EntityId,
    order: usize,
    entries: EntryBytes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct EntityEnds {
    first: usize,
    last: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct SignalKey {
    subject: EntityId,
    order: usize,
}

#[derive(Debug)]
struct PendingSignal {
    signal: MobSignal,
    packet: Option<Bytes>,
    recipients: Recipients,
}

impl PendingSignal {
    fn packet(&mut self, subject: EntityId) -> Option<Bytes> {
        if self.packet.is_none() {
            self.packet = self.signal.encode(subject).unwrap_or_else(|error| {
                tracing::warn!("a signal did not encode: {error:#}");
                None
            });
        }
        self.packet.clone()
    }
}

#[derive(Debug)]
struct Subject {
    viewer: ViewerId,
    uuid: Uuid,
    motion: Motion,
    attributes: SubjectAttributes,
    held: EntryBytes,
    spawn_profile: Option<PlayerProfile>,
    is_hidden: bool,
}

impl Subject {
    fn write_change(&mut self, id: VarInt, bytes: &mut BytesMut) {
        if let Err(error) = self.attributes.write_unsent(id, bytes) {
            tracing::warn!("the attributes of a player did not encode: {error:#}");
        }
        self.attributes.mark_sent();
    }

    fn write_entries(&self, id: VarInt, unsent: &[UnsentEntries], bytes: &mut BytesMut) {
        for UnsentEntries { entries, .. } in unsent {
            if let Err(error) = write_record_of(id, entries, bytes) {
                tracing::warn!(
                    viewer = ?self.viewer,
                    "the entries of a player did not encode: {error:#}"
                );
            }
        }
    }
}

impl EntityCodec {
    fn delimiter(&mut self) -> Result<Bytes, PacketError> {
        if let Some(delimiter) = &self.delimiter {
            return Ok(delimiter.clone());
        }
        Ok(self
            .delimiter
            .insert(record(&ClientboundBundleDelimiter)?)
            .clone())
    }

    fn join(&mut self, subject: EntityId, spawn: &PlayerSpawn) {
        self.unsent.retain(|unsent| unsent.subject != subject);
        self.owners.insert(spawn.viewer, subject);
        self.debug.remove_viewer(spawn.viewer);
        self.delivery.remember(spawn.viewer);
        self.subjects.insert(
            subject,
            Subject {
                viewer: spawn.viewer,
                uuid: spawn.uuid,
                motion: Motion::new(&spawn.pose, self.tick),
                attributes: SubjectAttributes::new(mcrs_minecraft_entity::attribute_bases(
                    EntityType::Player,
                )),
                held: spawn.held.clone(),
                spawn_profile: spawn.spawn_profile.clone(),
                is_hidden: false,
            },
        );
    }

    fn despawn(&mut self, subject: EntityId) {
        let Some(state) = self.subjects.remove(&subject) else {
            return;
        };
        let viewer = state.viewer;
        if self.owners.get(&viewer) == Some(&subject) {
            self.owners.remove(&viewer);
            self.debug.remove_viewer(viewer);
            self.delivery.remember(viewer);
            self.closed.insert(viewer, OnEqual::Keep);
        }
    }

    fn apply_events(&mut self, delta: &TileDelta<ReplicationData>) {
        for SubjectEvent { subject, event } in &delta.events {
            let subject = *subject;
            if matches!(
                event,
                EntityEvent::Hide | EntityEvent::Show | EntityEvent::Respawn | EntityEvent::Despawn
            ) {
                self.end_entity(subject);
            }
            match event {
                EntityEvent::Spawn(data) | EntityEvent::Move(data) | EntityEvent::Data(data) => {
                    match data {
                        ReplicationData::Player(data) => self.apply_player(subject, data),
                        ReplicationData::Mob(report) => self.apply_mob(subject, report),
                    }
                }
                EntityEvent::Enter { .. }
                | EntityEvent::Leave { .. }
                | EntityEvent::Hide
                | EntityEvent::Show
                | EntityEvent::Respawn => {}
                EntityEvent::Despawn if self.mobs.contains(subject) => {
                    self.mobs.despawn(subject);
                    self.debug.remove_subject(subject);
                }
                EntityEvent::Despawn => self.despawn(subject),
            }
        }
        if !self.closed.is_empty() {
            self.holds.remove_viewers(&self.closed);
            self.closed.clear();
        }
    }

    fn end_entity(&mut self, subject: EntityId) {
        let end = self.next_signal;
        self.ended_entities
            .entry(subject)
            .and_modify(|ends| ends.last = end)
            .or_insert(EntityEnds {
                first: end,
                last: end,
            });
    }

    fn entity_start(&self, subject: EntityId) -> usize {
        self.ended_entities
            .get(&subject)
            .map_or(0, |ends| ends.last)
    }

    fn hide_gone_entities(&mut self, table: &CrowdTable) {
        for &subject in table.changed_entities() {
            if table.change(subject) == EntityChange::Gone
                && let Some(state) = self.subjects.get_mut(&subject)
            {
                state.is_hidden = true;
            }
        }
    }

    fn apply_player(&mut self, subject: EntityId, data: &PlayerData) {
        match data {
            PlayerData::Spawn(spawn) => self.join(subject, spawn),
            PlayerData::Pose(pose) => {
                if let Some(state) = self.subjects.get_mut(&subject) {
                    state.motion.record(pose);
                    self.moving.push(subject);
                }
            }
            PlayerData::Attribute(attribute) => {
                if let Some(state) = self.subjects.get_mut(&subject) {
                    state.attributes.record(attribute);
                    self.restated.push(subject);
                }
            }
            PlayerData::Reported(report) => {
                if let Some(state) = self.subjects.get_mut(&subject) {
                    state.held.clone_from(&report.held);
                    let order = self
                        .unsent
                        .last()
                        .map_or(0, |last| last.order.wrapping_add(1));
                    self.unsent.push(UnsentEntries {
                        subject,
                        order,
                        entries: report.changed.clone(),
                    });
                    self.restated.push(subject);
                }
            }
            PlayerData::Swing {
                hand,
                animation,
                duration,
                recipients,
            } => {
                let swing = MobSignal::Swing {
                    hand: *hand,
                    animation: *animation,
                    duration: *duration,
                };
                self.signal(subject, swing, *recipients);
            }
            PlayerData::Signal(signal) => self.signal(subject, *signal, signal.recipients()),
            PlayerData::SpawnProfile(profile) => {
                if let Some(state) = self.subjects.get_mut(&subject) {
                    state.spawn_profile.clone_from(profile);
                }
            }
            PlayerData::DebugReceiver(receiver) => {
                if let Some(state) = self.subjects.get(&subject) {
                    self.debug.set_receiver(state.viewer, *receiver);
                }
            }
        }
    }

    fn apply_mob(&mut self, subject: EntityId, report: &MobReport) {
        match report {
            MobReport::Spawn(spawn) => self.mobs.spawn(subject, spawn, self.tick),
            MobReport::Move(state) => self.mobs.record(subject, *state, self.tick),
            MobReport::Stack(stack) => self.mobs.record_stack(subject, stack),
            MobReport::Entries(entries) => self.mobs.record_entries(subject, entries),
            MobReport::Attribute(attribute) => self.mobs.record_attribute(subject, attribute),
            MobReport::Debug(change) => {
                if self.mobs.contains(subject) {
                    self.debug.record(subject, change);
                }
            }
            MobReport::Signal(signal @ MobSignal::Swing { .. }) => {
                self.signal(subject, *signal, signal.recipients());
            }
            MobReport::Signal(signal) => {
                if !self.holds.holders(subject).is_empty() {
                    self.signal(subject, *signal, signal.recipients());
                }
            }
            _ => tracing::warn!("the codec does not know a kind of mob report"),
        }
    }

    fn signal(&mut self, subject: EntityId, signal: MobSignal, recipients: Recipients) {
        self.make_room(subject, signal);
        let key = SignalKey {
            subject,
            order: self.next_signal,
        };
        self.next_signal = self.next_signal.wrapping_add(1);
        let pending = PendingSignal {
            signal,
            recipients,
            packet: None,
        };
        self.signals.insert(key, pending);
    }

    fn make_room(&mut self, subject: EntityId, signal: MobSignal) {
        let start = self.entity_start(subject);
        let of_entity = SignalKey {
            subject,
            order: start,
        }..=SignalKey {
            subject,
            order: usize::MAX,
        };
        let waiting = self.signals.range(of_entity);
        if waiting.clone().count() < SIGNALS_OF_AN_ENTITY {
            return;
        }
        let kind = mem::discriminant(&signal);
        let mut same_kind =
            waiting.filter(|(_, pending)| mem::discriminant(&pending.signal) == kind);
        if let Some(oldest) = same_kind.next().map(|(&key, _)| key) {
            self.signals.remove(&oldest);
        }
    }

    fn send_signals(&mut self) {
        self.next_signal = 0;
        let ended_entities = mem::take(&mut self.ended_entities);
        for (SignalKey { subject, order }, mut pending) in mem::take(&mut self.signals) {
            let owner = self.subjects.get(&subject).map(|state| state.viewer);
            let of_last_entity = ended_entities
                .get(&subject)
                .is_some_and(|ends| order < ends.last);
            let holders = if of_last_entity {
                &[]
            } else {
                self.holds.holders(subject)
            };
            let informed = owner.filter(|_| pending.recipients == Recipients::SelfAndObservers);
            for viewer in holders.iter().copied().chain(informed) {
                let Some(packet) = pending.packet(subject) else {
                    break;
                };
                self.delivery.owe(viewer, packet);
            }
        }
    }

    fn write_moves(&mut self, tick: u64, table: &mut CrowdTable) {
        let Self {
            moving, subjects, ..
        } = self;
        moving.sort_unstable();
        moving.dedup();
        moving.retain(|&subject| {
            let Some(state) = subjects.get_mut(&subject).filter(|state| !state.is_hidden) else {
                return false;
            };
            state.motion.write_due(subject, tick, table);
            !state.motion.is_settled()
        });
    }

    fn write_signals(&mut self, table: &mut CrowdTable) {
        let mut signals = self.signals.iter_mut().peekable();
        while let Some(&(&SignalKey { subject, .. }, _)) = signals.peek() {
            let state = self.subjects.get(&subject);
            if state.is_none_or(|state| state.is_hidden) {
                while signals.next_if(|(key, _)| key.subject == subject).is_some() {}
                continue;
            }
            let start = self
                .ended_entities
                .get(&subject)
                .map_or(0, |ends| ends.last);
            table.write(subject, Part::Signals, |bytes| {
                while let Some((key, pending)) = signals.next_if(|(key, _)| key.subject == subject)
                {
                    if key.order < start {
                        continue;
                    }
                    if let Some(packet) = pending.packet(subject) {
                        bytes.extend_from_slice(&packet);
                    }
                }
            });
        }
    }

    fn write_state(&mut self, table: &mut CrowdTable) {
        self.restated.sort_unstable();
        self.restated.dedup();
        self.unsent
            .sort_unstable_by_key(|unsent| (unsent.subject, unsent.order));
        for subject in self.restated.drain(..) {
            let Some(state) = self.subjects.get_mut(&subject) else {
                continue;
            };
            if state.is_hidden {
                state.attributes.mark_sent();
                continue;
            }
            table.write(subject, Part::State, |bytes| {
                state.write_change(wire_id(subject), bytes);
                state.write_entries(wire_id(subject), unsent_of(&self.unsent, subject), bytes);
            });
        }
        self.unsent.clear();
    }

    fn last_signals(&mut self, subject: EntityId) -> impl Iterator<Item = Bytes> {
        let ended = self.ended_entities.get(&subject).map(|ends| ends.first);
        let last = self.signals.range_mut(
            SignalKey { subject, order: 0 }..SignalKey {
                subject,
                order: ended.unwrap_or(usize::MAX),
            },
        );
        last.filter(|(_, pending)| pending.signal.precedes_removal())
            .filter_map(move |(_, pending)| pending.packet(subject))
    }

    fn release_all(&mut self, viewer: ViewerId, subjects: &[EntityId], chunks: &mut Vec<Bytes>) {
        for &subject in subjects {
            if self.holds.remove(viewer, subject) {
                chunks.extend(self.last_signals(subject));
            }
            self.mobs.lose(viewer, subject);
            self.debug.lose(viewer, subject);
        }
        let entity_ids: Vec<VarInt> = subjects.iter().copied().map(wire_id).collect();
        match record(&ClientboundRemoveEntities { entity_ids }) {
            Ok(removal) => chunks.push(removal),
            Err(error) => tracing::warn!("a removal did not encode: {error:#}"),
        }
    }

    fn spawn_bundle(&mut self, subject: EntityId) -> Result<Option<Bytes>, PacketError> {
        let delimiter = self.delimiter()?;
        let Some(state) = self.subjects.get(&subject) else {
            return Ok(None);
        };
        let mut bundle = BytesMut::new();
        bundle.extend_from_slice(&delimiter);
        if let Some(profile) = &state.spawn_profile {
            let add = AddProfile {
                uuid: state.uuid,
                profile,
            };
            write_record(&mut bundle, &add)?;
        }
        let id = wire_id(subject);
        write_record(
            &mut bundle,
            &add_player(id, state.uuid, state.motion.spawn_base()),
        )?;
        write_record_of(id, &state.held, &mut bundle)?;
        state.attributes.write_spawn(id, &mut bundle)?;
        bundle.extend_from_slice(&delimiter);
        Ok(Some(bundle.freeze()))
    }
}

impl ReplicationCodec for EntityCodec {
    type Data = ReplicationData;
    type Input = PlayerInput;

    fn apply(&mut self, tick: u64, delta: &TileDelta<ReplicationData>) {
        self.tick = tick;
        self.apply_events(delta);
    }

    fn start_entity(&mut self, subject: EntityId) {
        if let Some(state) = self.subjects.get_mut(&subject) {
            state.motion.restart(self.tick);
            state.is_hidden = false;
        }
    }

    fn write_news(&mut self, tick: u64, table: &mut CrowdTable) {
        self.tick = tick;
        self.hide_gone_entities(table);
        self.write_moves(tick, table);
        self.write_signals(table);
        self.write_state(table);
    }

    fn write_removal(&mut self, subject: EntityId, table: &mut CrowdTable) {
        table.write(subject, Part::LastSignals, |bytes| {
            for packet in self.last_signals(subject) {
                bytes.extend_from_slice(&packet);
            }
        });
        table.write(subject, Part::Removal, |bytes| {
            let removal = ClientboundRemoveEntities {
                entity_ids: vec![wire_id(subject)],
            };
            if let Err(error) = write_record(bytes, &removal) {
                tracing::warn!("a removal did not encode: {error:#}");
            }
        });
    }

    fn write_spawn(&mut self, subject: EntityId, table: &mut CrowdTable) {
        match self.spawn_bundle(subject) {
            Ok(Some(bundle)) => table.put_spawn(subject, bundle),
            Ok(None) => {}
            Err(error) => tracing::warn!("a spawn bundle did not encode: {error:#}"),
        }
    }

    fn hold(&mut self, viewer: ViewerId, change: Hold<'_>, chunks: &mut Vec<Bytes>) {
        match change {
            Hold::Gain { subject } => {
                let gained = self.delimiter().and_then(|delimiter| {
                    self.mobs.gain(
                        viewer,
                        subject,
                        self.tick,
                        &delimiter,
                        &mut self.holds,
                        chunks,
                    )
                });
                if let Err(error) = gained {
                    tracing::warn!("the spawn bundle of a mob did not encode: {error:#}");
                }
            }
            Hold::Lose { subjects } => {
                self.release_all(viewer, subjects, chunks);
            }
            Hold::Forget => {
                self.delivery.drop_owed(viewer);
                self.mobs.forget(viewer);
                self.debug.forget(viewer);
                self.holds.remove_viewer(viewer);
                if self.owners.contains_key(&viewer) {
                    self.delivery.forget(viewer);
                }
            }
        }
    }

    fn tracking_range(&self, subject: EntityId) -> Option<u32> {
        self.mobs.tracking_range(subject)
    }

    fn position(&self, subject: EntityId) -> Option<[f64; 3]> {
        if let Some(position) = self.mobs.position(subject) {
            return Some(position);
        }
        Some(self.subjects.get(&subject)?.motion.position())
    }

    fn finish_tick(&mut self, tick: u64, out: &mut Vec<ViewerBytes>) {
        self.tick = tick;
        self.send_signals();
        self.mobs.finish_tick(tick, &self.holds, &mut self.delivery);
        self.debug
            .finish_tick(&self.holds, &self.mobs, &mut self.delivery);
        self.delivery.drain(out);
    }

    fn receive(&mut self, input: PlayerInput) {
        match input {
            PlayerInput::Backlog { viewer, backlog } => self.mobs.set_backlog(viewer, backlog),
        }
    }

    fn is_behind(&self, viewer: ViewerId) -> bool {
        self.mobs.is_behind(viewer)
    }
}

fn unsent_of(unsent: &[UnsentEntries], subject: EntityId) -> &[UnsentEntries] {
    let from = unsent.partition_point(|unsent| unsent.subject < subject);
    let to = unsent.partition_point(|unsent| unsent.subject <= subject);
    unsent.get(from..to).unwrap_or_default()
}

fn write_record_of(
    id: VarInt,
    entries: &EntryBytes,
    bytes: &mut BytesMut,
) -> Result<(), PacketError> {
    match EntityDataRecord::of(id, entries) {
        Some(record) => write_record(bytes, &record),
        None => Ok(()),
    }
}

fn add_player(id: VarInt, uuid: Uuid, base: &DeltaBase) -> ClientboundAddEntity {
    ClientboundAddEntity {
        id,
        uuid,
        kind: EntityType::Player,
        pos: base.position,
        movement: LpVec3(DVec3::ZERO),
        pitch: base.pitch,
        yaw: base.yaw,
        head_yaw: base.yaw,
        data: VarInt(0),
    }
}

#[cfg(test)]
mod tests {
    use mcrs_engine_tile_delta::is_update_due;
    use mcrs_minecraft_core::Look;
    use mcrs_minecraft_entity_key::TileKey;
    use mcrs_minecraft_item_stack_wire::WireStack;
    use mcrs_minecraft_protocol::Encode;
    use mcrs_minecraft_protocol_clientbound::clientbound::{
        ClientboundMoveEntityPos, ClientboundSetEntityData, ClientboundSwingAnimation,
        ClientboundTakeItemEntity, VecDelta,
    };
    use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry};
    use mcrs_minecraft_protocol_field::entity_data_index::SHARED_FLAGS;
    use mcrs_minecraft_protocol_field::{ByteAngle, Hand, SwingAnimationKind};
    use mcrs_minecraft_wire::Decode;
    use std::iter;

    use super::*;
    use crate::mob_spawn_fixture::mob_spawn;
    use mcrs_minecraft_replication::{MobSignal, MobSpawn, MobState, PlayerEntryReport, SpawnLook};

    const ITEM: EntityId = EntityId(7);
    const PLAYER: EntityId = EntityId(3);
    const VIEWER: ViewerId = ViewerId(1);

    fn stack(count: u8) -> WireStack {
        WireStack::decode(&mut &[count, 1, 0, 0][..]).unwrap()
    }

    fn apply(codec: &mut EntityCodec, tick: u64, events: Vec<EntityEvent<ReplicationData>>) {
        let delta = TileDelta {
            tile: TileKey::new(0, 0, 0),
            events: events
                .into_iter()
                .map(|event| SubjectEvent {
                    subject: ITEM,
                    event,
                })
                .collect(),
        };
        codec.apply(tick, &delta);
    }

    #[test]
    fn ien_net_001_004_item_spawns_with_stack_and_pickup_precedes_removal() {
        let mut codec = EntityCodec::default();
        let state = MobState {
            position: DVec3::new(0.5, -60.0, 0.5),
            on_ground: true,
            ..MobState::default()
        };
        apply(
            &mut codec,
            0,
            vec![EntityEvent::Spawn(
                MobReport::Spawn(MobSpawn {
                    look: SpawnLook::Item(stack(3)),
                    ..mob_spawn(EntityType::Item, state)
                })
                .into(),
            )],
        );

        let mut spawn = Vec::new();
        codec.hold(VIEWER, Hold::Gain { subject: ITEM }, &mut spawn);
        let id = wire_id(ITEM);
        let add = record(&ClientboundAddEntity {
            id,
            uuid: Uuid::nil(),
            kind: EntityType::Item,
            pos: state.position,
            movement: LpVec3(DVec3::ZERO),
            pitch: ByteAngle::default(),
            yaw: ByteAngle::default(),
            head_yaw: ByteAngle::default(),
            data: VarInt(0),
        })
        .unwrap();
        let data = record(&ClientboundSetEntityData {
            entity_id: id,
            metadata: Metadata(vec![MetadataEntry {
                index: 8,
                value: MetaDataValue::Slot(stack(3)),
            }]),
        })
        .unwrap();
        assert_eq!(
            spawn[1..3],
            [add, data],
            "the bundle holds add_entity of the type item, then the entity data of the stack"
        );
        assert_eq!(codec.tracking_range(ITEM), Some(6 * 16), "IEN-NET-002");

        apply(
            &mut codec,
            1,
            vec![
                EntityEvent::Data(
                    MobReport::Signal(MobSignal::Taken {
                        collector: PLAYER,
                        amount: 3,
                    })
                    .into(),
                ),
                EntityEvent::Despawn,
            ],
        );
        let mut removal = Vec::new();
        codec.hold(VIEWER, Hold::Lose { subjects: &[ITEM] }, &mut removal);
        let take = record(&ClientboundTakeItemEntity {
            item_id: id,
            player_id: wire_id(PLAYER),
            amount: VarInt(3),
        })
        .unwrap();
        let remove = record(&ClientboundRemoveEntities {
            entity_ids: vec![id],
        })
        .unwrap();
        assert_eq!(removal, [take, remove], "take_item_entity goes first");
    }

    const OBSERVER_A: ViewerId = ViewerId(10);
    const OBSERVER_B: ViewerId = ViewerId(11);
    const LATE_VIEWER: ViewerId = ViewerId(12);
    const SUBJECT_VIEWER: ViewerId = ViewerId(13);

    fn player_spawn(viewer: ViewerId) -> PlayerSpawn {
        PlayerSpawn {
            viewer,
            uuid: Uuid::from_u128(99),
            pose: mcrs_minecraft_replication::Pose {
                position: DVec3::new(0.5, 64.0, 0.5),
                look: Look::default(),
            },
            spawn_profile: None,
            held: EntryBytes::default(),
        }
    }

    fn setup_player_codec() -> EntityCodec {
        let mut codec = EntityCodec::default();
        let spawn = player_spawn(SUBJECT_VIEWER);
        codec.apply(
            0,
            &TileDelta {
                tile: TileKey::new(0, 0, 0),
                events: vec![SubjectEvent {
                    subject: PLAYER,
                    event: EntityEvent::Spawn(PlayerData::Spawn(spawn).into()),
                }],
            },
        );
        assert_eq!(finish_by_viewer(&mut codec, 0), BTreeMap::new());
        codec
    }

    fn finish_by_viewer(codec: &mut EntityCodec, tick: u64) -> BTreeMap<ViewerId, Vec<Bytes>> {
        let mut finished = Vec::new();
        codec.finish_tick(tick, &mut finished);
        let mut by_viewer: BTreeMap<ViewerId, Vec<Bytes>> = BTreeMap::new();
        for ViewerBytes { viewer, chunks } in finished {
            by_viewer.entry(viewer).or_default().extend(chunks);
        }
        by_viewer
    }

    fn swing_event(
        hand: Hand,
        animation: SwingAnimationKind,
        duration: i32,
        recipients: Recipients,
    ) -> SubjectEvent<ReplicationData> {
        SubjectEvent {
            subject: PLAYER,
            event: EntityEvent::Data(
                PlayerData::Swing {
                    hand,
                    animation,
                    duration,
                    recipients,
                }
                .into(),
            ),
        }
    }

    fn setup_pig_codec(pig: EntityId) -> EntityCodec {
        let mut codec = EntityCodec::default();
        let state = MobState {
            position: DVec3::new(1.5, 64.0, 1.5),
            on_ground: true,
            ..MobState::default()
        };
        codec.apply(
            0,
            &TileDelta {
                tile: TileKey::new(0, 0, 0),
                events: vec![SubjectEvent {
                    subject: pig,
                    event: EntityEvent::Spawn(
                        MobReport::Spawn(MobSpawn {
                            uuid: Uuid::from_u128(44),
                            ..mob_spawn(EntityType::Pig, state)
                        })
                        .into(),
                    ),
                }],
            },
        );
        let mut out = Vec::new();
        for viewer in [OBSERVER_A, OBSERVER_B] {
            codec.hold(viewer, Hold::Gain { subject: pig }, &mut out);
        }
        let _ = finish_by_viewer(&mut codec, 0);
        codec
    }

    #[test]
    fn mob_swings_share_one_buffer_never_replay_and_skip_lost_or_despawned() {
        let pig = EntityId(44);
        let mut codec = setup_pig_codec(pig);
        let mob_swing = |hand, animation, duration| SubjectEvent {
            subject: pig,
            event: EntityEvent::Data(
                MobReport::Signal(MobSignal::Swing {
                    hand,
                    animation,
                    duration,
                })
                .into(),
            ),
        };
        codec.apply(
            1,
            &TileDelta {
                tile: TileKey::new(0, 0, 0),
                events: vec![mob_swing(Hand::Off, SwingAnimationKind::Stab, 15)],
            },
        );
        let by_viewer = finish_by_viewer(&mut codec, 1);
        let expected = record(&ClientboundSwingAnimation {
            entity_id: wire_id(pig),
            hand: Hand::Off,
            animation: SwingAnimationKind::Stab,
            duration: VarInt(15),
        })
        .unwrap();
        let observer_a = by_viewer.get(&OBSERVER_A).expect("observer A");
        let observer_b = by_viewer.get(&OBSERVER_B).expect("observer B");
        assert_eq!(observer_a.as_slice(), std::slice::from_ref(&expected));
        assert_eq!(observer_b.as_slice(), std::slice::from_ref(&expected));
        assert_eq!(
            observer_a[0].as_ptr(),
            observer_b[0].as_ptr(),
            "mob observers share one encoded Bytes buffer"
        );

        let mut late = Vec::new();
        codec.hold(LATE_VIEWER, Hold::Gain { subject: pig }, &mut late);
        assert!(
            !late.contains(&expected),
            "SWG-DST-002: mob swing never replays on late join"
        );

        codec.apply(
            2,
            &TileDelta {
                tile: TileKey::new(0, 0, 0),
                events: vec![
                    mob_swing(Hand::Main, SwingAnimationKind::Whack, 6),
                    SubjectEvent {
                        subject: pig,
                        event: EntityEvent::Despawn,
                    },
                ],
            },
        );
        let mut farewell = Vec::new();
        for viewer in [OBSERVER_A, OBSERVER_B, LATE_VIEWER] {
            codec.hold(viewer, Hold::Lose { subjects: &[pig] }, &mut farewell);
        }
        let whack = record(&ClientboundSwingAnimation {
            entity_id: wire_id(pig),
            hand: Hand::Main,
            animation: SwingAnimationKind::Whack,
            duration: VarInt(6),
        })
        .unwrap();
        assert!(
            !farewell.contains(&whack),
            "despawned mob must not emit SwingAnimation as a farewell"
        );
        let after = finish_by_viewer(&mut codec, 2);
        assert!(
            after
                .values()
                .all(|chunks| chunks.iter().all(|chunk| chunk != &whack)),
            "same-tick despawn suppresses mob SwingAnimation"
        );
    }

    fn publish_player(
        codec: &mut EntityCodec,
        tick: u64,
        events: &[EntityEvent<ReplicationData>],
    ) -> CrowdTable {
        let events = events
            .iter()
            .map(|event| SubjectEvent {
                subject: PLAYER,
                event: event.clone(),
            })
            .collect();
        let tile = TileKey::new(0, 0, 0);
        codec.apply(tick, &TileDelta { tile, events });
        let mut table = CrowdTable::default();
        codec.write_news(tick, &mut table);
        codec.write_removal(PLAYER, &mut table);
        codec.write_spawn(PLAYER, &mut table);
        table
    }

    #[test]
    fn the_signals_of_a_player_are_records_of_the_entity_that_sent_them() {
        let swing =
            |recipients| swing_event(Hand::Main, SwingAnimationKind::Whack, 6, recipients).event;
        let signal = |signal| EntityEvent::Data(PlayerData::Signal(signal).into());
        let whack = record(&ClientboundSwingAnimation {
            entity_id: wire_id(PLAYER),
            hand: Hand::Main,
            animation: SwingAnimationKind::Whack,
            duration: VarInt(6),
        })
        .unwrap();
        let packet = |signal: MobSignal| signal.encode(PLAYER).unwrap().unwrap();
        let (died, removed) = (packet(MobSignal::Died), packet(MobSignal::Removed));
        let drown = packet(MobSignal::Drown);
        let none = Bytes::new();
        let kept = Bytes::from([&drown[..], &whack.repeat(7)].concat());
        let rows = [
            (
                "a crowd of swings keeps the newest ones and each other signal",
                iter::once(signal(MobSignal::Drown))
                    .chain(iter::repeat_n(swing(Recipients::Observers), 20))
                    .collect(),
                [&kept, &drown, &drown],
            ),
            (
                "a body between two respawns sends nothing",
                vec![
                    signal(MobSignal::Died),
                    EntityEvent::Respawn,
                    signal(MobSignal::Drown),
                    swing(Recipients::Observers),
                    EntityEvent::Respawn,
                    signal(MobSignal::Removed),
                ],
                [&removed, &died, &drown],
            ),
            (
                "a swing for observers",
                vec![swing(Recipients::Observers)],
                [&whack, &none, &none],
            ),
            (
                "a swing that the player sees too",
                vec![swing(Recipients::SelfAndObservers)],
                [&whack, &none, &whack],
            ),
            (
                "a player that drowns sees it too, and a viewer that loses it as well",
                vec![signal(MobSignal::Drown)],
                [&drown, &drown, &drown],
            ),
            (
                "the last signal is ready for a viewer that loses the player",
                vec![signal(MobSignal::Removed)],
                [&removed, &removed, &none],
            ),
            (
                "a respawn ends the body that sent the first signals",
                vec![
                    signal(MobSignal::Died),
                    swing(Recipients::Observers),
                    EntityEvent::Respawn,
                    signal(MobSignal::Removed),
                ],
                [&removed, &died, &none],
            ),
            (
                "a hidden player sends its last signal first",
                vec![signal(MobSignal::Removed), EntityEvent::Hide],
                [&none, &removed, &none],
            ),
            (
                "a player that leaves sends its last signal and no swing",
                vec![
                    swing(Recipients::SelfAndObservers),
                    signal(MobSignal::Removed),
                    EntityEvent::Despawn,
                ],
                [&none, &removed, &none],
            ),
        ];
        for (case, events, expected) in rows {
            check_signals(case, &events, expected, &whack);
        }
    }

    fn check_signals(
        case: &str,
        events: &[EntityEvent<ReplicationData>],
        [signals, last_signals, own]: [&Bytes; 3],
        whack: &Bytes,
    ) {
        let mut codec = setup_player_codec();
        let table = publish_player(&mut codec, 1, events);
        let mut sent = finish_by_viewer(&mut codec, 1);
        assert_eq!(
            [
                table.part(PLAYER, Part::Signals),
                table.part(PLAYER, Part::LastSignals),
                &sent.remove(&SUBJECT_VIEWER).unwrap_or_default().concat(),
            ],
            [&signals[..], &last_signals[..], &own[..]],
            "{case}"
        );
        assert_eq!(sent, BTreeMap::new(), "{case}: only the player itself");
        let removal = record(&ClientboundRemoveEntities {
            entity_ids: vec![wire_id(PLAYER)],
        });
        assert_eq!(table.part(PLAYER, Part::Removal), &removal.unwrap()[..]);
        if let Some(spawn) = table.spawn(PLAYER) {
            assert!(
                !spawn.windows(whack.len()).any(|bytes| bytes == &whack[..]),
                "{case}: SWG-DST-002"
            );
        }
        let next = publish_player(&mut codec, 2, &[]);
        assert!(
            next.part(PLAYER, Part::Signals).is_empty(),
            "{case}: no replay"
        );
    }

    #[test]
    fn a_hidden_player_makes_no_row_and_its_first_records_start_from_its_spawn() {
        let mut codec = setup_player_codec();
        let tile = TileKey::new(0, 0, 0);
        let step = |x: f64| {
            let pose = mcrs_minecraft_replication::Pose {
                position: DVec3::new(x, 64.0, 0.5),
                look: Look::default(),
            };
            EntityEvent::Move(PlayerData::Pose(pose).into())
        };
        let swing = || {
            let recipients = Recipients::Observers;
            swing_event(Hand::Main, SwingAnimationKind::Whack, 6, recipients).event
        };
        let mut news = |tick, events: Vec<EntityEvent<ReplicationData>>, change| {
            let events = events.into_iter().map(|event| SubjectEvent {
                subject: PLAYER,
                event,
            });
            let events = events.collect();
            codec.apply(tick, &TileDelta { tile, events });
            let mut table = CrowdTable::default();
            match change {
                EntityChange::Same => {}
                EntityChange::Renewed => codec.start_entity(PLAYER),
                EntityChange::Gone => table.change_entity(PLAYER, EntityChange::Gone),
            }
            codec.write_news(tick, &mut table);
            finish_by_viewer(&mut codec, tick);
            table
        };
        let updates = |table: &CrowdTable| {
            [Part::Update, Part::Signals, Part::State]
                .into_iter()
                .filter(|&part| table.pick(PLAYER, part).is_some())
                .count()
        };
        let gone = vec![step(1.0), swing(), EntityEvent::Hide];
        assert_eq!(updates(&news(1, gone, EntityChange::Gone)), 0);
        for tick in 2..200 {
            let hidden = news(
                tick,
                vec![step(tick as f64), swing(), entries(2)],
                EntityChange::Same,
            );
            assert!(hidden.is_empty(), "tick {tick}");
        }
        let back = vec![step(200.0), EntityEvent::Show];
        assert_eq!(updates(&news(200, back, EntityChange::Renewed)), 0);

        let due = (201..).find(|&tick| is_update_due(PLAYER, tick)).unwrap();
        let shown = news(due, vec![step(200.5), entries(0)], EntityChange::Same);
        let id = wire_id(PLAYER);
        let moved = record(&ClientboundMoveEntityPos {
            entity_id: id,
            delta: VecDelta::Linear([2048, 0, 0]),
            on_ground: true,
        })
        .unwrap();
        assert_eq!(shown.part(PLAYER, Part::Update), &moved[..]);
        assert_eq!(shown.part(PLAYER, Part::State), &flags_record(0)[..]);
    }

    fn flags(shared_flags: i8) -> MetadataEntry<'static> {
        MetadataEntry {
            index: SHARED_FLAGS,
            value: MetaDataValue::Byte(shared_flags),
        }
    }

    fn entries(shared_flags: i8) -> EntityEvent<ReplicationData> {
        let mut changed = Vec::new();
        flags(shared_flags).encode(&mut changed).unwrap();
        let report = PlayerEntryReport {
            changed: EntryBytes::copy_of(&changed),
            held: EntryBytes::default(),
        };
        EntityEvent::Data(PlayerData::Reported(report).into())
    }

    fn flags_record(shared_flags: i8) -> Bytes {
        record(&ClientboundSetEntityData {
            entity_id: wire_id(PLAYER),
            metadata: Metadata(vec![flags(shared_flags)]),
        })
        .unwrap()
    }

    #[test]
    fn the_last_value_goes_out_last_after_another_player_joins_again() {
        const OTHER: EntityId = EntityId(5);
        let mut codec = setup_player_codec();
        let other = |event| SubjectEvent {
            subject: OTHER,
            event,
        };
        let player = |event| SubjectEvent {
            subject: PLAYER,
            event,
        };
        let join = || {
            other(EntityEvent::Spawn(
                PlayerData::Spawn(player_spawn(LATE_VIEWER)).into(),
            ))
        };
        let events = vec![
            join(),
            other(entries(1)),
            other(entries(2)),
            player(entries(2)),
            join(),
            player(entries(8)),
        ];
        let tile = TileKey::new(0, 0, 0);
        codec.apply(1, &TileDelta { tile, events });
        let mut table = CrowdTable::default();
        codec.write_news(1, &mut table);
        assert_eq!(
            table.part(PLAYER, Part::State),
            [flags_record(2), flags_record(8)].concat()
        );
    }

    #[test]
    fn a_shown_player_spawns_where_it_stands() {
        let mut codec = setup_player_codec();
        let pose = mcrs_minecraft_replication::Pose {
            position: DVec3::new(500.0, 70.0, -500.0),
            look: Look::default(),
        };
        let events = [
            EntityEvent::Hide,
            EntityEvent::Move(PlayerData::Pose(pose).into()),
            EntityEvent::Show,
        ];
        publish_player(&mut codec, 1, &events);
        codec.start_entity(PLAYER);
        let table = publish_player(&mut codec, 1, &[]);

        let base = DeltaBase::new(&pose);
        let add = record(&add_player(wire_id(PLAYER), Uuid::from_u128(99), &base)).unwrap();
        let spawn = table.spawn(PLAYER).unwrap();
        assert!(spawn.windows(add.len()).any(|bytes| bytes == add));
    }
}
