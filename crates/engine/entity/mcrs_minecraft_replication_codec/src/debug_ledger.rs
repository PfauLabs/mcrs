use std::collections::BTreeMap;
use std::mem;

use bytes::Bytes;
use mcrs_engine_tile_delta::ViewerId;
use mcrs_minecraft_debug_value::{DebugChange, DebugType, DebugUpdate, DebugValue, PathCountdown};
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundDebugEntityValue;
use mcrs_minecraft_replication::{DebugReceiver, record, wire_id};

use crate::delivery::Delivery;
use crate::hold_set::HoldSet;
use crate::mob_trackers::MobTrackers;

const COUNTDOWN_STEP: i32 = 10;

#[derive(Debug, Default)]
pub(crate) struct DebugLedger {
    current: BTreeMap<Topic, Current>,
    changed: BTreeMap<Topic, Option<DebugValue>>,
    revision: u64,
    receivers: BTreeMap<ViewerId, DebugReceiver>,
    held: BTreeMap<ViewerId, BTreeMap<Topic, Held>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Topic {
    subject: EntityId,
    kind: DebugType,
}

impl Topic {
    fn of(subject: EntityId) -> impl Iterator<Item = Self> {
        DebugValue::KINDS
            .into_iter()
            .map(move |kind| Self { subject, kind })
    }
}

#[derive(Debug)]
struct Current {
    value: DebugValue,
    revision: u64,
}

#[derive(Clone, Copy, Debug)]
struct Held {
    revision: u64,
    countdown: Option<PathCountdown>,
}

impl Current {
    fn held(&self) -> Held {
        let countdown = match &self.value {
            DebugValue::Path(path) => Some(path.countdown),
            DebugValue::Goals(_) => None,
        };
        Held {
            revision: self.revision,
            countdown,
        }
    }
}

impl Held {
    fn is_stale(self, now: Self) -> bool {
        self.revision != now.revision
            || match (self.countdown, now.countdown) {
                (Some(PathCountdown(VarInt(held))), Some(PathCountdown(VarInt(now)))) => {
                    now > held || now < held && now % COUNTDOWN_STEP == 0
                }
                _ => false,
            }
    }
}

impl DebugLedger {
    pub(crate) fn record(&mut self, subject: EntityId, change: &DebugChange) {
        let topic = Topic {
            subject,
            kind: change.kind(),
        };
        match change {
            DebugChange::Update(update) => {
                let value = match update {
                    DebugUpdate::Set(value) => Some(value.clone()),
                    DebugUpdate::Clear(_) => None,
                };
                self.changed.insert(topic, value);
            }
            DebugChange::Countdown(countdown) => {
                let value = match self.changed.get_mut(&topic) {
                    Some(changed) => changed.as_mut(),
                    None => self
                        .current
                        .get_mut(&topic)
                        .map(|current| &mut current.value),
                };
                if let Some(DebugValue::Path(path)) = value {
                    path.countdown = *countdown;
                }
            }
        }
    }

    pub(crate) fn remove_subject(&mut self, subject: EntityId) {
        for topic in Topic::of(subject) {
            self.current.remove(&topic);
            self.changed.remove(&topic);
        }
    }

    pub(crate) fn set_receiver(&mut self, viewer: ViewerId, receiver: DebugReceiver) {
        if receiver.types.is_empty() {
            self.remove_viewer(viewer);
            return;
        }
        self.receivers.insert(viewer, receiver);
        if let Some(held) = self.held.get_mut(&viewer) {
            held.retain(|topic, _| receiver.types.contains(topic.kind));
        }
    }

    pub(crate) fn remove_viewer(&mut self, viewer: ViewerId) {
        self.receivers.remove(&viewer);
        self.held.remove(&viewer);
    }

    pub(crate) fn lose(&mut self, viewer: ViewerId, subject: EntityId) {
        if let Some(held) = self.held.get_mut(&viewer) {
            for topic in Topic::of(subject) {
                held.remove(&topic);
            }
        }
    }

    pub(crate) fn forget(&mut self, viewer: ViewerId) {
        self.held.remove(&viewer);
    }

    pub(crate) fn finish_tick(
        &mut self,
        holds: &HoldSet,
        mobs: &MobTrackers,
        delivery: &mut Delivery,
    ) {
        self.settle();
        if self.receivers.is_empty() {
            return;
        }
        self.send_values(holds, mobs, delivery);
        self.send_clears(mobs, delivery);
    }

    fn settle(&mut self) {
        for (topic, value) in mem::take(&mut self.changed) {
            let Some(value) = value else {
                self.current.remove(&topic);
                continue;
            };
            match self.current.get_mut(&topic) {
                Some(current) if is_same_but_countdown(&current.value, &value) => {
                    current.value = value;
                }
                _ => {
                    self.revision = self.revision.wrapping_add(1);
                    let revision = self.revision;
                    self.current.insert(topic, Current { value, revision });
                }
            }
        }
    }

    fn send_values(&mut self, holds: &HoldSet, mobs: &MobTrackers, delivery: &mut Delivery) {
        for (&topic, current) in &self.current {
            let now = current.held();
            let mut packet = None;
            for &viewer in holds.holders(topic.subject) {
                let receives = self
                    .receivers
                    .get(&viewer)
                    .is_some_and(|receiver| receiver.receives(topic.kind));
                if !receives || mobs.is_behind(viewer) {
                    continue;
                }
                let held = self.held.entry(viewer).or_default();
                if held.get(&topic).is_some_and(|held| !held.is_stale(now)) {
                    continue;
                }
                if packet.is_none() {
                    packet = encode(topic, DebugUpdate::Set(current.value.clone()));
                }
                let Some(packet) = &packet else {
                    break;
                };
                delivery.owe(viewer, packet.clone());
                held.insert(topic, now);
            }
        }
    }

    fn send_clears(&mut self, mobs: &MobTrackers, delivery: &mut Delivery) {
        for (&viewer, held) in &mut self.held {
            if mobs.is_behind(viewer) {
                continue;
            }
            let receiver = self.receivers.get(&viewer);
            held.retain(|&topic, _| {
                let is_kept = self.current.contains_key(&topic)
                    && receiver.is_some_and(|receiver| receiver.receives(topic.kind));
                if !is_kept && let Some(packet) = encode(topic, DebugUpdate::Clear(topic.kind)) {
                    delivery.owe(viewer, packet);
                }
                is_kept
            });
        }
    }
}

fn is_same_but_countdown(left: &DebugValue, right: &DebugValue) -> bool {
    match (left, right) {
        (DebugValue::Path(left), DebugValue::Path(right)) => left.route == right.route,
        _ => left == right,
    }
}

fn encode(topic: Topic, update: DebugUpdate) -> Option<Bytes> {
    let packet = ClientboundDebugEntityValue {
        entity_id: wire_id(topic.subject),
        update,
    };
    record(&packet)
        .inspect_err(|error| tracing::warn!("a debug value did not encode: {error:#}"))
        .ok()
}

#[cfg(test)]
mod tests {
    use glam::DVec3;
    use mcrs_engine_tile_delta::{
        EntityEvent, Hold, ReplicationCodec, SubjectEvent, TileDelta, ViewerId,
    };
    use mcrs_minecraft_core::Look;
    use mcrs_minecraft_debug_value::{
        DebugChange, DebugGoal, DebugGoals, DebugPath, DebugType, DebugTypes, DebugUpdate,
        DebugValue, GoalName, PathCountdown, PathRoute,
    };
    use mcrs_minecraft_entity_key::{EntityId, TileKey};
    use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
    use mcrs_minecraft_protocol::{Packet, VarInt, record_packets};
    use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundDebugEntityValue;
    use mcrs_minecraft_replication::{
        DebugReceiver, EntryBytes, MobReport, MobState, OperatorStatus, PlayerData, PlayerEntries,
        PlayerSpawn, Pose, ReplicationData, wire_id,
    };
    use mcrs_minecraft_wire::Decode;
    use mcrs_voxel::BlockPos;
    use uuid::Uuid;

    use crate::entity_codec::EntityCodec;
    use crate::mob_spawn_fixture::mob_spawn;

    const PLAYER: EntityId = EntityId(3);
    const MOB: EntityId = EntityId(7);
    const VIEWER: ViewerId = ViewerId(1);
    const BOTH: [DebugType; 2] = [DebugType::GoalSelectors, DebugType::EntityPaths];

    fn path(countdown: i32) -> DebugValue {
        DebugValue::Path(DebugPath {
            route: PathRoute {
                reached: true,
                next: 0,
                target: BlockPos::new(1, 64, 0),
                nodes: Vec::new(),
                open: Vec::new(),
                closed: Vec::new(),
                targets: Vec::new(),
                waypoint_distance: 0.45,
            },
            countdown: PathCountdown(VarInt(countdown)),
        })
    }

    fn goals() -> DebugValue {
        DebugValue::Goals(DebugGoals(vec![DebugGoal {
            priority: VarInt(5),
            running: true,
            name: GoalName::from("minecraft:stroll"),
        }]))
    }

    fn set(value: DebugValue) -> ReplicationData {
        MobReport::Debug(DebugChange::Update(DebugUpdate::Set(value))).into()
    }

    fn receiver(types: &[DebugType], operator: OperatorStatus) -> ReplicationData {
        PlayerData::DebugReceiver(DebugReceiver {
            types: types.iter().copied().collect::<DebugTypes>(),
            operator,
        })
        .into()
    }

    fn operator(types: &[DebugType]) -> ReplicationData {
        receiver(types, OperatorStatus::Operator)
    }

    fn sent(update: DebugUpdate) -> (ViewerId, ClientboundDebugEntityValue) {
        let packet = ClientboundDebugEntityValue {
            entity_id: wire_id(MOB),
            update,
        };
        (VIEWER, packet)
    }

    fn values(viewer: ViewerId, chunks: &[u8]) -> Vec<(ViewerId, ClientboundDebugEntityValue)> {
        record_packets(chunks)
            .filter_map(|packet| {
                let mut packet = packet.unwrap();
                let id = VarInt::decode(&mut packet).unwrap().0;
                (id == ClientboundDebugEntityValue::ID).then(|| {
                    (
                        viewer,
                        ClientboundDebugEntityValue::decode(&mut packet).unwrap(),
                    )
                })
            })
            .collect()
    }

    struct Edge {
        codec: EntityCodec,
        tick: u64,
    }

    impl Edge {
        fn new() -> Self {
            let mut edge = Self {
                codec: EntityCodec::default(),
                tick: 0,
            };
            edge.event(
                PLAYER,
                EntityEvent::Spawn(
                    PlayerData::Spawn(PlayerSpawn {
                        viewer: VIEWER,
                        uuid: Uuid::nil(),
                        pose: Pose {
                            position: DVec3::ZERO,
                            look: Look::default(),
                        },
                        spawn_profile: None,
                        attributes: Vec::new(),
                        entries: PlayerEntries::default(),
                        held: EntryBytes::default(),
                    })
                    .into(),
                ),
            );
            let mob = mob_spawn(EntityType::Pig, MobState::default());
            edge.event(MOB, EntityEvent::Spawn(MobReport::Spawn(mob).into()));
            edge
        }

        fn event(&mut self, subject: EntityId, event: EntityEvent<ReplicationData>) {
            let delta = TileDelta {
                tile: TileKey::new(0, 0, 0),
                events: vec![SubjectEvent { subject, event }],
            };
            self.codec.apply(self.tick, &delta);
        }

        fn mob(&mut self, data: ReplicationData) {
            self.event(MOB, EntityEvent::Data(data));
        }

        fn player(&mut self, data: ReplicationData) {
            self.event(PLAYER, EntityEvent::Data(data));
        }

        fn hold(&mut self, change: Hold<'_>) -> Vec<(ViewerId, ClientboundDebugEntityValue)> {
            let mut chunks = Vec::new();
            self.codec.hold(VIEWER, change, &mut chunks);
            chunks
                .iter()
                .flat_map(|chunk| values(VIEWER, chunk))
                .collect()
        }

        fn gain(&mut self) {
            assert_eq!(self.hold(Hold::Gain { subject: MOB }), []);
        }

        fn lose(&mut self) {
            assert_eq!(self.hold(Hold::Lose { subjects: &[MOB] }), []);
        }

        fn tick(&mut self) -> Vec<(ViewerId, ClientboundDebugEntityValue)> {
            let mut finished = Vec::new();
            self.codec.finish_tick(self.tick, &mut finished);
            self.tick += 1;
            let mut sent: Vec<_> = finished
                .iter()
                .flat_map(|sent| {
                    sent.chunks
                        .iter()
                        .flat_map(|chunk| values(sent.viewer, chunk))
                })
                .collect();
            sent.sort_by_key(|(_, packet)| packet.update.kind());
            sent
        }
    }

    fn holding_both() -> Edge {
        let mut edge = Edge::new();
        edge.player(operator(&BOTH));
        edge.gain();
        edge.mob(set(path(100)));
        edge.mob(set(goals()));
        assert_eq!(edge.tick(), both());
        edge
    }

    fn both() -> Vec<(ViewerId, ClientboundDebugEntityValue)> {
        vec![
            sent(DebugUpdate::Set(goals())),
            sent(DebugUpdate::Set(path(100))),
        ]
    }

    #[test]
    fn dbgv_val_003_a_receiver_gets_the_current_value_after_the_spawn_bundle() {
        let mut edge = Edge::new();
        edge.player(operator(&BOTH));
        edge.mob(set(path(100)));
        edge.mob(MobReport::Debug(DebugChange::Countdown(PathCountdown(VarInt(97)))).into());
        assert_eq!(edge.tick(), []);
        edge.gain();
        assert_eq!(edge.tick(), [sent(DebugUpdate::Set(path(97)))]);
        assert_eq!(edge.tick(), []);
    }

    #[test]
    fn dbgv_val_002_only_an_operator_with_the_type_is_a_receiver() {
        for (case, data) in [
            ("no operator", receiver(&BOTH, OperatorStatus::NotOperator)),
            ("no subscription", operator(&[])),
            ("another type", operator(&[DebugType::Bees])),
        ] {
            let mut edge = Edge::new();
            edge.player(data);
            edge.gain();
            edge.mob(set(path(100)));
            edge.mob(set(goals()));
            assert_eq!(edge.tick(), [], "{case}");
        }
    }

    #[test]
    fn dbgv_pth_007_a_change_of_only_the_countdown_goes_out_in_steps_of_10_and_at_a_reset() {
        let mut edge = Edge::new();
        edge.player(operator(&BOTH));
        edge.gain();
        edge.mob(set(path(100)));
        assert_eq!(edge.tick(), [sent(DebugUpdate::Set(path(100)))]);
        for (countdown, is_sent) in [
            (99, false),
            (95, false),
            (91, false),
            (90, true),
            (89, false),
            (100, true),
            (99, false),
            (80, true),
            (0, true),
        ] {
            edge.mob(
                MobReport::Debug(DebugChange::Countdown(PathCountdown(VarInt(countdown)))).into(),
            );
            let expected = is_sent.then(|| sent(DebugUpdate::Set(path(countdown))));
            assert_eq!(
                edge.tick(),
                Vec::from_iter(expected),
                "the countdown {countdown}"
            );
        }
    }

    #[test]
    fn dbgv_val_005_the_end_of_a_value_or_of_a_receiver() {
        type Step = fn(&mut Edge);
        let clear = |kind| sent(DebugUpdate::Clear(kind));
        let cases: [(&str, Step, Vec<_>, Step, Vec<_>); 6] = [
            (
                "the path ends",
                |edge| {
                    let update = DebugUpdate::Clear(DebugType::EntityPaths);
                    edge.mob(MobReport::Debug(DebugChange::Update(update)).into());
                },
                vec![clear(DebugType::EntityPaths)],
                |edge| edge.mob(set(path(100))),
                vec![sent(DebugUpdate::Set(path(100)))],
            ),
            (
                "the operator status goes",
                |edge| edge.player(receiver(&BOTH, OperatorStatus::NotOperator)),
                vec![
                    clear(DebugType::GoalSelectors),
                    clear(DebugType::EntityPaths),
                ],
                |edge| edge.player(operator(&BOTH)),
                both(),
            ),
            (
                "the request removes one type",
                |edge| edge.player(operator(&[DebugType::GoalSelectors])),
                vec![],
                |edge| edge.player(operator(&BOTH)),
                vec![sent(DebugUpdate::Set(path(100)))],
            ),
            (
                "the request removes each type",
                |edge| edge.player(operator(&[])),
                vec![],
                |edge| edge.player(operator(&BOTH)),
                both(),
            ),
            (
                "a request removes each type and the next one of the tick adds them",
                |edge| {
                    edge.player(operator(&[]));
                    edge.player(operator(&BOTH));
                },
                both(),
                |_| {},
                vec![],
            ),
            ("the pairing ends", Edge::lose, vec![], Edge::gain, both()),
        ];
        for (case, end, ended, start, started) in cases {
            let mut edge = holding_both();
            end(&mut edge);
            assert_eq!(edge.tick(), ended, "{case}");
            assert_eq!(edge.tick(), [], "{case}: once");
            start(&mut edge);
            assert_eq!(edge.tick(), started, "{case}: back");
        }
    }
}
