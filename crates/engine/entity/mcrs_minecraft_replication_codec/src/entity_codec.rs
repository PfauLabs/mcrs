use crate::delivery::Delivery;
use crate::delta_base::DeltaBase;
use crate::equipment_ledger::EquipmentLedger;
use crate::hold_set::HoldSet;
use crate::list_packets::{Profile, game_mode_packet};
use crate::mob_trackers::MobTrackers;
use crate::motion::Motion;
use crate::player_input::PlayerInput;
use crate::player_list::{Dispatch, Member, PlayerList, ProfileNeed};
use crate::subject_attributes::SubjectAttributes;
use bytes::{Bytes, BytesMut};
use glam::DVec3;
use mcrs_engine_tile_delta::{
    BlobKind, EntityEvent, Hold, ReplicationCodec, SubjectEvent, SubjectRange, Tier, TileBlob,
    TileDelta, ViewerBytes, ViewerId,
};
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_profile::Property;
use mcrs_minecraft_protocol::game::ClientboundBundleDelimiter;
use mcrs_minecraft_protocol::{Result, VarInt};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundAddEntity, ClientboundRemoveEntities, ClientboundSetEntityData,
};
use mcrs_minecraft_protocol_field::LpVec3;
use mcrs_minecraft_protocol_field::entity::Metadata;
use mcrs_minecraft_replication::{
    Listing, MobReport, MobSignal, PlayerData, PlayerEntries, PlayerSpawn, Recipients,
    ReplicationData, record, wire_id,
};
use std::collections::BTreeMap;
use std::mem;
use uuid::Uuid;

#[derive(Debug, Default)]
pub struct EntityCodec {
    list: PlayerList,
    subjects: BTreeMap<EntityId, Subject>,
    owners: BTreeMap<ViewerId, EntityId>,
    holds: HoldSet,
    latency: BTreeMap<ViewerId, i32>,
    tick: u64,
    generation: u64,
    delimiter: Option<Bytes>,
    delivery: Delivery,
    dispatches: Vec<Dispatch>,
    mobs: MobTrackers,
    equipment: EquipmentLedger,
    attributed: Vec<EntityId>,
    posed: Vec<EntityId>,
    signals: BTreeMap<SignalKey, PendingSignal>,
    respawns: BTreeMap<EntityId, usize>,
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
    username: String,
    properties: Vec<Property>,
    motion: Motion,
    game_mode: GameMode,
    attributes: SubjectAttributes,
    entries: PlayerEntries,
    sent_entries: PlayerEntries,
    listing: Listing,
}

impl Subject {
    fn profile(&self) -> Profile<'_> {
        Profile {
            id: self.uuid,
            username: &self.username,
            properties: &self.properties,
        }
    }
}

impl EntityCodec {
    fn delimiter(&mut self) -> Result<Bytes> {
        if let Some(delimiter) = &self.delimiter {
            return Ok(delimiter.clone());
        }
        Ok(self
            .delimiter
            .insert(record(&ClientboundBundleDelimiter)?)
            .clone())
    }

    fn join(&mut self, subject: EntityId, spawn: &PlayerSpawn) {
        self.generation = self.generation.wrapping_add(1);
        self.owners.insert(spawn.viewer, subject);
        self.delivery.remember(spawn.viewer);
        self.list.join(subject, spawn.viewer.0, spawn.uuid);
        self.subjects.insert(
            subject,
            Subject {
                viewer: spawn.viewer,
                uuid: spawn.uuid,
                username: spawn.username.clone(),
                properties: spawn.properties.clone(),
                motion: Motion::new(&spawn.pose, self.tick),
                game_mode: spawn.game_mode,
                attributes: SubjectAttributes::with_stored(
                    mcrs_minecraft_entity::attribute_bases(EntityType::Player),
                    spawn.attributes.clone(),
                ),
                entries: spawn.entries,
                sent_entries: spawn.entries,
                listing: spawn.listing,
            },
        );
    }

    fn change_game_mode(&mut self, subject: EntityId, game_mode: GameMode) -> Result<()> {
        let Some(state) = self.subjects.get_mut(&subject) else {
            return Ok(());
        };
        if state.game_mode == game_mode {
            return Ok(());
        }
        state.game_mode = game_mode;
        let packet = game_mode_packet(state.uuid, game_mode)?;
        let holders: Vec<ViewerId> = self
            .list
            .holders(subject)
            .filter_map(|holder| self.subjects.get(&holder))
            .map(|holder| holder.viewer)
            .collect();
        for viewer in holders {
            self.delivery.owe(viewer, packet.clone());
        }
        Ok(())
    }

    fn despawn(&mut self, subject: EntityId) -> Result<()> {
        self.generation = self.generation.wrapping_add(1);
        let Some(state) = self.subjects.remove(&subject) else {
            return Ok(());
        };
        let viewer = state.viewer;
        if self.owners.get(&viewer) == Some(&subject) {
            self.owners.remove(&viewer);
            self.delivery.remember(viewer);
            self.latency.remove(&viewer);
            self.holds.remove_viewer(viewer);
        }
        if let Some(packet) = self.list.leave(subject)? {
            self.delivery.owe(viewer, packet);
        }
        Ok(())
    }

    fn apply_events(&mut self, delta: &TileDelta<ReplicationData>) -> Result<()> {
        let mut entered = Vec::new();
        for SubjectEvent { subject, event } in &delta.events {
            let subject = *subject;
            match event {
                EntityEvent::Spawn(data) | EntityEvent::Move(data) | EntityEvent::Data(data) => {
                    match data {
                        ReplicationData::Player(data) => self.apply_player(subject, data)?,
                        ReplicationData::Mob(report) => self.apply_mob(subject, report),
                        ReplicationData::Equipment(stacks) => {
                            self.equipment.record(subject, stacks);
                        }
                    }
                }
                EntityEvent::Enter { .. } if self.mobs.contains(subject) => {}
                EntityEvent::Enter { .. } => {
                    self.generation = self.generation.wrapping_add(1);
                    entered.push(subject);
                }
                EntityEvent::Leave { .. } | EntityEvent::Hide => {}
                EntityEvent::Show => self.restart_motion(subject),
                EntityEvent::Respawn => {
                    self.respawns.entry(subject).or_insert(self.signals.len());
                    self.restart_motion(subject);
                }
                EntityEvent::Despawn => {
                    self.equipment.forget(subject);
                    if self.mobs.contains(subject) {
                        self.mobs.despawn(subject);
                    } else {
                        self.despawn(subject)?;
                    }
                }
            }
        }
        for subject in entered {
            self.refresh(subject);
        }
        Ok(())
    }

    fn apply_player(&mut self, subject: EntityId, data: &PlayerData) -> Result<()> {
        match data {
            PlayerData::Spawn(spawn) => self.join(subject, spawn),
            PlayerData::Pose(pose) => {
                if let Some(state) = self.subjects.get_mut(&subject) {
                    state.motion.record(self.tick, pose);
                }
            }
            PlayerData::GameMode(game_mode) => self.change_game_mode(subject, *game_mode)?,
            PlayerData::Attribute(attribute) => {
                if let Some(state) = self.subjects.get_mut(&subject) {
                    state.attributes.record(attribute);
                    self.attributed.push(subject);
                }
            }
            PlayerData::Entries(entries) => {
                if let Some(state) = self.subjects.get_mut(&subject) {
                    state.entries = *entries;
                    self.posed.push(subject);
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
            PlayerData::Listing(listing) => self.set_listing(subject, *listing),
        }
        Ok(())
    }

    fn set_listing(&mut self, subject: EntityId, listing: Listing) {
        if let Some(state) = self.subjects.get_mut(&subject)
            && state.listing != listing
        {
            state.listing = listing;
            self.generation = self.generation.wrapping_add(1);
        }
    }

    fn apply_mob(&mut self, subject: EntityId, report: &MobReport) {
        match report {
            MobReport::Spawn(spawn) => self.mobs.spawn(subject, spawn, self.tick),
            MobReport::Move(state) => self.mobs.record(subject, *state),
            MobReport::Stack(stack) => self.mobs.record_stack(subject, stack),
            MobReport::Entries(entries) => self.mobs.record_entries(subject, entries),
            MobReport::Attribute(attribute) => self.mobs.record_attribute(subject, attribute),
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

    fn restart_motion(&mut self, subject: EntityId) {
        if let Some(state) = self.subjects.get_mut(&subject) {
            state.motion.restart(self.tick);
        }
    }

    fn signal(&mut self, subject: EntityId, signal: MobSignal, recipients: Recipients) {
        let key = SignalKey {
            subject,
            order: self.signals.len(),
        };
        let pending = PendingSignal {
            signal,
            recipients,
            packet: None,
        };
        self.signals.insert(key, pending);
    }

    fn send_signals(&mut self) {
        let respawns = mem::take(&mut self.respawns);
        for (SignalKey { subject, order }, mut pending) in mem::take(&mut self.signals) {
            let owner = self.subjects.get(&subject).map(|state| state.viewer);
            let of_last_body = respawns.get(&subject).is_some_and(|&start| order < start);
            let holders = if of_last_body {
                &[]
            } else {
                self.holds.holders(subject)
            };
            let observers = holders
                .iter()
                .copied()
                .filter(|&viewer| Some(viewer) != owner);
            let informed = owner.filter(|_| pending.recipients == Recipients::SelfAndObservers);
            for viewer in observers.chain(informed) {
                let Some(packet) = pending.packet(subject) else {
                    break;
                };
                self.delivery.owe(viewer, packet);
            }
        }
    }

    fn write_blob(
        &mut self,
        subjects: &[EntityId],
        mut write: impl FnMut(&mut Motion, VarInt, &mut BytesMut) -> Result<()>,
    ) -> Result<TileBlob> {
        let mut bytes = BytesMut::new();
        let mut ranges = Vec::new();
        for &subject in subjects {
            let Some(state) = self.subjects.get_mut(&subject) else {
                continue;
            };
            let start = bytes.len();
            write(&mut state.motion, wire_id(subject), &mut bytes)?;
            if bytes.len() > start {
                ranges.push(SubjectRange {
                    subject,
                    range: start..bytes.len(),
                });
            }
        }
        Ok(TileBlob {
            bytes: bytes.freeze(),
            ranges,
        })
    }

    fn release_all(&mut self, viewer: ViewerId, subjects: &[EntityId], chunks: &mut Vec<Bytes>) {
        let own = self.owners.get(&viewer).copied();
        for &subject in subjects {
            if self.holds.remove(viewer, subject) {
                let end = self.respawns.get(&subject).copied().unwrap_or(usize::MAX);
                let last = self.signals.range_mut(
                    SignalKey { subject, order: 0 }..SignalKey {
                        subject,
                        order: end,
                    },
                );
                chunks.extend(
                    last.filter(|(_, pending)| pending.signal.precedes_removal())
                        .filter_map(|(_, pending)| pending.packet(subject)),
                );
            }
            if self.mobs.lose(viewer, subject) {
                continue;
            }
            if let Some(own) = own {
                self.list.release(own, subject, self.tick);
            }
        }
        let entity_ids: Vec<VarInt> = subjects.iter().copied().map(wire_id).collect();
        match record(&ClientboundRemoveEntities { entity_ids }) {
            Ok(removal) => chunks.push(removal),
            Err(error) => tracing::warn!("a removal did not encode: {error:#}"),
        }
    }

    fn spawn_chunks(
        &mut self,
        viewer: ViewerId,
        subject: EntityId,
        tier: Tier,
        chunks: &mut Vec<Bytes>,
    ) -> Result<()> {
        let delimiter = self.delimiter()?;
        let Some(state) = self.subjects.get_mut(&subject) else {
            return Ok(());
        };
        let uuid = state.uuid;
        let Some(add_player) = state
            .motion
            .spawn(tier, |base| add_player(wire_id(subject), uuid, base))?
        else {
            return Ok(());
        };
        let need = match self.owners.get(&viewer) {
            Some(&own) => self.list.acquire(own, subject),
            None => ProfileNeed::Send,
        };
        let profile = match need {
            ProfileNeed::Send => Some(self.list.profile_packet(
                subject,
                &state.profile(),
                state.game_mode,
            )?),
            ProfileNeed::Skip => None,
        };
        chunks.push(delimiter.clone());
        chunks.extend(profile);
        chunks.push(add_player);
        let entries = state.entries.changed_from(Some(&PlayerEntries::default()));
        if !entries.is_empty() {
            chunks.push(record(&ClientboundSetEntityData {
                entity_id: wire_id(subject),
                metadata: Metadata(entries),
            })?);
        }
        let mut attributes = BytesMut::new();
        state
            .attributes
            .write_spawn(wire_id(subject), &mut attributes)?;
        if !attributes.is_empty() {
            chunks.push(attributes.freeze());
        }
        chunks.extend(self.equipment.spawn_packet(viewer, subject)?);
        chunks.push(delimiter);
        self.holds.insert(viewer, subject);
        Ok(())
    }

    fn spawn_mob(
        &mut self,
        viewer: ViewerId,
        subject: EntityId,
        chunks: &mut Vec<Bytes>,
    ) -> Result<()> {
        let delimiter = self.delimiter()?;
        let equipment = self.equipment.spawn_packet(viewer, subject)?;
        let Some(spawn) = self
            .mobs
            .gain(viewer, subject, self.tick, &mut self.holds)?
        else {
            return Ok(());
        };
        chunks.push(delimiter.clone());
        chunks.extend(spawn);
        chunks.extend(equipment);
        chunks.push(delimiter);
        Ok(())
    }

    fn send_attributes(&mut self) {
        let Self {
            attributed,
            subjects,
            holds,
            delivery,
            ..
        } = self;
        for subject in attributed.drain(..) {
            let Some(state) = subjects.get_mut(&subject) else {
                continue;
            };
            let mut bytes = BytesMut::new();
            if let Err(error) = state.attributes.write_unsent(wire_id(subject), &mut bytes) {
                tracing::warn!("the attributes of a player did not encode: {error:#}");
                continue;
            }
            state.attributes.mark_sent();
            if bytes.is_empty() {
                continue;
            }
            let packet = bytes.freeze();
            for &viewer in holds.holders(subject) {
                delivery.owe(viewer, packet.clone());
            }
        }
    }

    fn send_entries(&mut self) {
        let Self {
            posed,
            subjects,
            holds,
            delivery,
            ..
        } = self;
        for subject in posed.drain(..) {
            let Some(state) = subjects.get_mut(&subject) else {
                continue;
            };
            let changed = state.entries.changed_from(Some(&state.sent_entries));
            state.sent_entries = state.entries;
            if changed.is_empty() {
                continue;
            }
            let packet = match record(&ClientboundSetEntityData {
                entity_id: wire_id(subject),
                metadata: Metadata(changed),
            }) {
                Ok(packet) => packet,
                Err(error) => {
                    tracing::warn!("the pose entries of a player did not encode: {error:#}");
                    continue;
                }
            };
            for &viewer in holds.holders(subject) {
                delivery.owe(viewer, packet.clone());
            }
        }
    }

    fn update_list(&mut self) -> Result<()> {
        let mut roster: Vec<Member<'_>> = Vec::new();
        if self.list.reads_roster(self.tick, self.generation) {
            roster.extend(self.subjects.iter().map(|(&subject, state)| {
                Member {
                    player: subject,
                    position: state
                        .motion
                        .latest()
                        .map_or_else(Default::default, |pose| pose.position),
                    profile: state.profile(),
                    game_mode: state.game_mode,
                    latency: self.latency.get(&state.viewer).copied().unwrap_or(0),
                    listing: state.listing,
                }
            }));
        }
        let holds = &self.holds;
        let subjects = &self.subjects;
        let sees = |viewer: EntityId, subject: EntityId| {
            subjects
                .get(&viewer)
                .is_some_and(|state| holds.contains(state.viewer, subject))
        };
        let result = self.list.update(
            self.tick,
            self.generation,
            &roster,
            sees,
            &mut self.dispatches,
        );
        let mut dispatches = mem::take(&mut self.dispatches);
        for Dispatch { viewer, packet } in dispatches.drain(..) {
            if let Some(state) = self.subjects.get(&viewer) {
                self.delivery.owe(state.viewer, packet);
            }
        }
        self.dispatches = dispatches;
        result
    }
}

impl ReplicationCodec for EntityCodec {
    type Data = ReplicationData;
    type Input = PlayerInput;

    fn apply(&mut self, tick: u64, delta: &TileDelta<ReplicationData>) {
        self.tick = tick;
        if let Err(error) = self.apply_events(delta) {
            tracing::warn!("the events of a tile did not encode: {error:#}");
        }
    }

    fn blob(&mut self, tick: u64, tier: Tier, subjects: &[EntityId], kind: BlobKind) -> TileBlob {
        match kind {
            BlobKind::Keyframe => self
                .write_blob(subjects, |motion, id, bytes| match motion.base(tier) {
                    Some(base) => base.keyframe(id, bytes),
                    None => Ok(()),
                })
                .unwrap_or_else(|error| {
                    tracing::warn!("a keyframe of a tile did not encode: {error:#}");
                    TileBlob::default()
                }),
            BlobKind::Delta => {
                self.tick = tick;
                self.write_blob(subjects, |motion, id, bytes| {
                    motion.encode(id, tier, tick, bytes)
                })
                .unwrap_or_else(|error| {
                    tracing::warn!("the moves of a tile did not encode: {error:#}");
                    TileBlob::default()
                })
            }
        }
    }

    fn refresh(&mut self, subject: EntityId) {
        if let Some(state) = self.subjects.get_mut(&subject) {
            state.motion.refresh();
        }
    }

    fn hold(&mut self, viewer: ViewerId, change: Hold<'_>, chunks: &mut Vec<Bytes>) {
        match change {
            Hold::Gain { subject, .. } if self.mobs.contains(subject) => {
                if let Err(error) = self.spawn_mob(viewer, subject, chunks) {
                    tracing::warn!("the spawn bundle of a mob did not encode: {error:#}");
                }
            }
            Hold::Gain { subject, tier } => {
                if let Err(error) = self.spawn_chunks(viewer, subject, tier, chunks) {
                    tracing::warn!("a spawn bundle did not encode: {error:#}");
                }
            }
            Hold::Lose { subjects } => {
                self.release_all(viewer, subjects, chunks);
            }
            Hold::Forget => {
                self.delivery.drop_owed(viewer);
                self.mobs.forget(viewer);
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
        let pose = self.subjects.get(&subject)?.motion.latest()?;
        Some(pose.position.to_array())
    }

    fn finish_tick(&mut self, tick: u64, out: &mut Vec<ViewerBytes>) {
        self.tick = tick;
        self.send_signals();
        self.send_attributes();
        self.send_entries();
        self.equipment.send(&self.holds, &mut self.delivery);
        self.mobs.finish_tick(tick, &self.holds, &mut self.delivery);
        if let Err(error) = self.update_list() {
            tracing::warn!("the player list did not encode: {error:#}");
        }
        self.delivery.drain(out);
    }

    fn receive(&mut self, input: PlayerInput) {
        match input {
            PlayerInput::Latency { viewer, latency } => {
                self.latency.insert(viewer, latency);
            }
            PlayerInput::Backlog { viewer, backlog } => self.mobs.set_backlog(viewer, backlog),
        }
    }
}

fn add_player(id: VarInt, uuid: Uuid, base: &DeltaBase) -> Result<Bytes> {
    record(&ClientboundAddEntity {
        id,
        uuid,
        kind: EntityType::Player,
        pos: base.position,
        movement: LpVec3(DVec3::ZERO),
        pitch: base.pitch,
        yaw: base.yaw,
        head_yaw: base.yaw,
        data: VarInt(0),
    })
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_core::Look;
    use mcrs_minecraft_entity_key::TileKey;
    use mcrs_minecraft_item_stack_wire::WireStack;
    use mcrs_minecraft_protocol_clientbound::clientbound::{
        ClientboundSetEntityData, ClientboundSwingAnimation, ClientboundTakeItemEntity,
    };
    use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry};
    use mcrs_minecraft_protocol_field::{ByteAngle, Hand, SwingAnimationKind};
    use mcrs_minecraft_wire::Decode;

    use super::*;
    use crate::mob_spawn_fixture::mob_spawn;
    use mcrs_minecraft_replication::{MobSignal, MobSpawn, MobState, SpawnLook};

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
        codec.hold(
            VIEWER,
            Hold::Gain {
                subject: ITEM,
                tier: Tier::NEAREST,
            },
            &mut spawn,
        );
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

    fn setup_swing_codec() -> EntityCodec {
        use mcrs_minecraft_replication::Pose;

        let mut codec = EntityCodec::default();
        let spawn = PlayerSpawn {
            viewer: SUBJECT_VIEWER,
            uuid: Uuid::from_u128(99),
            username: "Alice".to_owned(),
            properties: Vec::new(),
            pose: Pose {
                position: DVec3::new(0.5, 64.0, 0.5),
                look: Look::default(),
            },
            game_mode: GameMode::Survival,
            listing: Listing::Listed,
            attributes: Vec::new(),
            entries: PlayerEntries::default(),
        };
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
        let mut out = Vec::new();
        for viewer in [OBSERVER_A, OBSERVER_B, SUBJECT_VIEWER] {
            codec.hold(
                viewer,
                Hold::Gain {
                    subject: PLAYER,
                    tier: Tier::NEAREST,
                },
                &mut out,
            );
        }
        let mut drained = Vec::new();
        codec.finish_tick(0, &mut drained);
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

    #[test]
    fn player_swings_share_one_encoded_buffer_across_observers_only_and_never_replay() {
        let mut codec = setup_swing_codec();
        codec.apply(
            1,
            &TileDelta {
                tile: TileKey::new(0, 0, 0),
                events: vec![swing_event(
                    Hand::Off,
                    SwingAnimationKind::Stab,
                    9,
                    Recipients::Observers,
                )],
            },
        );
        let packets_by_viewer = finish_by_viewer(&mut codec, 1);
        let expected = record(&ClientboundSwingAnimation {
            entity_id: wire_id(PLAYER),
            hand: Hand::Off,
            animation: SwingAnimationKind::Stab,
            duration: VarInt(9),
        })
        .unwrap();

        let observer_a = packets_by_viewer.get(&OBSERVER_A).expect("observer A");
        let observer_b = packets_by_viewer.get(&OBSERVER_B).expect("observer B");
        assert_eq!(observer_a.as_slice(), std::slice::from_ref(&expected));
        assert_eq!(observer_b.as_slice(), std::slice::from_ref(&expected));
        assert_eq!(
            observer_a[0].as_ptr(),
            observer_b[0].as_ptr(),
            "SWG-PKT-001: observers share one encoded Bytes buffer"
        );
        assert!(
            !packets_by_viewer.contains_key(&SUBJECT_VIEWER),
            "SWG-DST-001: observer-only swing excludes actor"
        );

        let mut late_spawn = Vec::new();
        codec.hold(
            LATE_VIEWER,
            Hold::Gain {
                subject: PLAYER,
                tier: Tier::NEAREST,
            },
            &mut late_spawn,
        );
        assert!(
            !late_spawn.contains(&expected),
            "SWG-DST-002: transient swing never enters spawn backlog"
        );
    }

    #[test]
    fn self_included_player_swing_reaches_owner_once_and_works_without_observers() {
        let mut codec = setup_swing_codec();
        codec.apply(
            1,
            &TileDelta {
                tile: TileKey::new(0, 0, 0),
                events: vec![swing_event(
                    Hand::Main,
                    SwingAnimationKind::Whack,
                    6,
                    Recipients::SelfAndObservers,
                )],
            },
        );
        let by_viewer = finish_by_viewer(&mut codec, 1);
        let expected = record(&ClientboundSwingAnimation {
            entity_id: wire_id(PLAYER),
            hand: Hand::Main,
            animation: SwingAnimationKind::Whack,
            duration: VarInt(6),
        })
        .unwrap();
        let owner = by_viewer.get(&SUBJECT_VIEWER).expect("owner");
        let observer_a = by_viewer.get(&OBSERVER_A).expect("observer A");
        let observer_b = by_viewer.get(&OBSERVER_B).expect("observer B");
        assert_eq!(owner.as_slice(), std::slice::from_ref(&expected));
        assert_eq!(observer_a.as_slice(), std::slice::from_ref(&expected));
        assert_eq!(observer_b.as_slice(), std::slice::from_ref(&expected));
        assert_eq!(
            owner[0].as_ptr(),
            observer_a[0].as_ptr(),
            "owner and observers share one encoded Bytes buffer"
        );

        let mut lost = Vec::new();
        for viewer in [OBSERVER_A, OBSERVER_B, SUBJECT_VIEWER] {
            codec.hold(
                viewer,
                Hold::Lose {
                    subjects: &[PLAYER],
                },
                &mut lost,
            );
        }
        codec.apply(
            2,
            &TileDelta {
                tile: TileKey::new(0, 0, 0),
                events: vec![swing_event(
                    Hand::Off,
                    SwingAnimationKind::Stab,
                    12,
                    Recipients::SelfAndObservers,
                )],
            },
        );
        let solo = finish_by_viewer(&mut codec, 2);
        let solo_expected = record(&ClientboundSwingAnimation {
            entity_id: wire_id(PLAYER),
            hand: Hand::Off,
            animation: SwingAnimationKind::Stab,
            duration: VarInt(12),
        })
        .unwrap();
        assert_eq!(
            solo.get(&SUBJECT_VIEWER).map(Vec::as_slice),
            Some(std::slice::from_ref(&solo_expected)),
            "solo self-included swing still reaches its owner"
        );
        assert!(
            !solo.contains_key(&OBSERVER_A) && !solo.contains_key(&OBSERVER_B),
            "non-holding observers receive nothing"
        );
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
            codec.hold(
                viewer,
                Hold::Gain {
                    subject: pig,
                    tier: Tier::NEAREST,
                },
                &mut out,
            );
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
        codec.hold(
            LATE_VIEWER,
            Hold::Gain {
                subject: pig,
                tier: Tier::NEAREST,
            },
            &mut late,
        );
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

    #[test]
    fn player_swings_skip_lost_observers_and_same_tick_despawn() {
        let mut codec = setup_swing_codec();
        let expected = record(&ClientboundSwingAnimation {
            entity_id: wire_id(PLAYER),
            hand: Hand::Off,
            animation: SwingAnimationKind::Stab,
            duration: VarInt(9),
        })
        .unwrap();

        codec.apply(
            1,
            &TileDelta {
                tile: TileKey::new(0, 0, 0),
                events: vec![swing_event(
                    Hand::Off,
                    SwingAnimationKind::Stab,
                    9,
                    Recipients::Observers,
                )],
            },
        );
        let mut lost = Vec::new();
        codec.hold(
            OBSERVER_A,
            Hold::Lose {
                subjects: &[PLAYER],
            },
            &mut lost,
        );
        let by_viewer = finish_by_viewer(&mut codec, 1);
        assert!(
            !by_viewer.contains_key(&OBSERVER_A),
            "same-tick Hold::Lose must not receive SwingAnimation after RemoveEntities"
        );
        assert_eq!(
            by_viewer.get(&OBSERVER_B).map(Vec::as_slice),
            Some(std::slice::from_ref(&expected)),
            "remaining observer still receives the swing"
        );

        codec.apply(
            2,
            &TileDelta {
                tile: TileKey::new(0, 0, 0),
                events: vec![
                    swing_event(
                        Hand::Main,
                        SwingAnimationKind::Whack,
                        6,
                        Recipients::SelfAndObservers,
                    ),
                    SubjectEvent {
                        subject: PLAYER,
                        event: EntityEvent::Despawn,
                    },
                ],
            },
        );
        let whack = record(&ClientboundSwingAnimation {
            entity_id: wire_id(PLAYER),
            hand: Hand::Main,
            animation: SwingAnimationKind::Whack,
            duration: VarInt(6),
        })
        .unwrap();
        let mut left = Vec::new();
        codec.hold(
            OBSERVER_B,
            Hold::Lose {
                subjects: &[PLAYER],
            },
            &mut left,
        );
        let after_despawn = finish_by_viewer(&mut codec, 2);
        assert!(
            !left.contains(&whack),
            "a swing does not precede the removal"
        );
        assert!(
            after_despawn
                .values()
                .all(|chunks| chunks.iter().all(|chunk| chunk != &whack)),
            "same-tick Despawn must not emit a queued SwingAnimation"
        );
    }

    #[test]
    fn a_viewer_that_loses_a_player_gets_its_last_signal_before_the_removal() {
        let mut codec = setup_swing_codec();
        codec.apply(
            1,
            &TileDelta {
                tile: TileKey::new(0, 0, 0),
                events: vec![SubjectEvent {
                    subject: PLAYER,
                    event: EntityEvent::Data(PlayerData::Signal(MobSignal::Removed).into()),
                }],
            },
        );
        let mut lost = Vec::new();
        codec.hold(
            OBSERVER_A,
            Hold::Lose {
                subjects: &[PLAYER],
            },
            &mut lost,
        );
        let smoke = MobSignal::Removed.encode(PLAYER).unwrap().unwrap();
        let removal = record(&ClientboundRemoveEntities {
            entity_ids: vec![wire_id(PLAYER)],
        })
        .unwrap();
        assert_eq!(lost, [smoke.clone(), removal.clone()]);
        let finished = finish_by_viewer(&mut codec, 1);
        assert_eq!(
            (finished.get(&OBSERVER_A), finished.get(&OBSERVER_B)),
            (None, Some(&vec![smoke.clone()])),
            "each viewer gets the signal once"
        );

        codec.apply(
            2,
            &TileDelta {
                tile: TileKey::new(0, 0, 0),
                events: [
                    EntityEvent::Data(PlayerData::Signal(MobSignal::Removed).into()),
                    EntityEvent::Despawn,
                ]
                .map(|event| SubjectEvent {
                    subject: PLAYER,
                    event,
                })
                .into(),
            },
        );
        let mut left = Vec::new();
        codec.hold(
            OBSERVER_B,
            Hold::Lose {
                subjects: &[PLAYER],
            },
            &mut left,
        );
        assert_eq!(
            left,
            [smoke, removal],
            "a player that leaves the dimension sends its last signal first"
        );
    }

    #[test]
    fn a_signal_reaches_only_the_holders_of_the_body_that_sent_it() {
        let mut codec = setup_swing_codec();
        codec.apply(
            1,
            &TileDelta {
                tile: TileKey::new(0, 0, 0),
                events: [
                    EntityEvent::Data(PlayerData::Signal(MobSignal::Died).into()),
                    swing_event(
                        Hand::Main,
                        SwingAnimationKind::Whack,
                        6,
                        Recipients::Observers,
                    )
                    .event,
                    EntityEvent::Respawn,
                    EntityEvent::Data(PlayerData::Signal(MobSignal::Removed).into()),
                ]
                .map(|event| SubjectEvent {
                    subject: PLAYER,
                    event,
                })
                .into(),
            },
        );
        let mut renewed = Vec::new();
        for change in [
            Hold::Lose {
                subjects: &[PLAYER],
            },
            Hold::Gain {
                subject: PLAYER,
                tier: Tier::NEAREST,
            },
        ] {
            codec.hold(OBSERVER_A, change, &mut renewed);
        }
        let died = MobSignal::Died.encode(PLAYER).unwrap().unwrap();
        let removed = MobSignal::Removed.encode(PLAYER).unwrap().unwrap();
        assert_eq!(renewed.first(), Some(&died));
        assert!(!renewed.contains(&removed));
        assert_eq!(
            finish_by_viewer(&mut codec, 1).get(&OBSERVER_A),
            Some(&vec![removed])
        );
    }

    #[test]
    fn a_shown_player_spawns_where_it_stands_for_every_tier() {
        let mut codec = setup_swing_codec();
        let at = DVec3::new(500.0, 70.0, -500.0);
        let pose = mcrs_minecraft_replication::Pose {
            position: at,
            look: Look::default(),
        };
        codec.apply(
            1,
            &TileDelta {
                tile: TileKey::new(0, 0, 0),
                events: [
                    EntityEvent::Hide,
                    EntityEvent::Move(PlayerData::Pose(pose).into()),
                    EntityEvent::Show,
                ]
                .map(|event| SubjectEvent {
                    subject: PLAYER,
                    event,
                })
                .into(),
            },
        );
        let add = add_player(
            wire_id(PLAYER),
            Uuid::from_u128(99),
            &DeltaBase::new(&pose, 1),
        )
        .unwrap();
        for tier in Tier::ALL {
            let mut spawn = Vec::new();
            codec.hold(
                ViewerId(20 + tier.index() as u64),
                Hold::Gain {
                    subject: PLAYER,
                    tier,
                },
                &mut spawn,
            );
            assert!(spawn.contains(&add), "{tier:?}");
        }
    }

    #[test]
    fn a_drown_signal_reaches_both_the_owner_and_tracking_observers() {
        let mut codec = setup_swing_codec();
        codec.apply(
            1,
            &TileDelta {
                tile: TileKey::new(0, 0, 0),
                events: vec![SubjectEvent {
                    subject: PLAYER,
                    event: EntityEvent::Data(PlayerData::Signal(MobSignal::Drown).into()),
                }],
            },
        );
        let expected = MobSignal::Drown.encode(PLAYER).unwrap().unwrap();
        let sent = finish_by_viewer(&mut codec, 1);
        for viewer in [SUBJECT_VIEWER, OBSERVER_A, OBSERVER_B] {
            assert_eq!(
                sent.get(&viewer).map(Vec::as_slice),
                Some(std::slice::from_ref(&expected)),
                "viewer {viewer:?} must receive entity event 67 (drown)"
            );
        }
    }
}
