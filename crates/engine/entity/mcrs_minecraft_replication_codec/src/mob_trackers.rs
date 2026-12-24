use std::collections::{BTreeMap, BTreeSet};

use bytes::{Bytes, BytesMut};
use mcrs_engine_tile_delta::ViewerId;
use mcrs_minecraft_entity::attribute_bases;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_kind::TrackingRange;
use mcrs_minecraft_protocol::{Result, VarInt};
use rustc_hash::FxHashMap;
use uuid::Uuid;

use crate::delivery::Delivery;
use crate::hold_set::HoldSet;
use crate::mob_bundle::{KindEntries, LivingEntries, SyncedEntries};
use crate::mob_tracker::MobTracker;
use crate::player_input::Backlog;
use crate::subject_attributes::SubjectAttributes;
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_replication::{
    AttributeState, MobSpawn, MobState, ReportedEntry, SpawnLook, record, wire_id,
};

const BLOCKS_PER_COLUMN: u32 = 16;

const RESENDS_PER_TICK: usize = 1024;

#[derive(Debug, Default)]
pub(crate) struct MobTrackers {
    mobs: FxHashMap<EntityId, Mob>,
    scratch: BytesMut,
    behind: BTreeSet<ViewerId>,
    missed: BTreeMap<ViewerId, BTreeSet<EntityId>>,
}

#[derive(Debug)]
struct Mob {
    tracking_range: TrackingRange,
    uuid: Uuid,
    spawn_data: VarInt,
    tracker: MobTracker,
    attributes: SubjectAttributes,
}

impl MobTrackers {
    pub(crate) fn contains(&self, subject: EntityId) -> bool {
        self.mobs.contains_key(&subject)
    }

    pub(crate) fn spawn(&mut self, subject: EntityId, spawn: &MobSpawn, tick: u64) {
        let (entries, spawn_data) = match &spawn.look {
            SpawnLook::Mob(looks) => (
                SyncedEntries::of_mob(LivingEntries::of(&spawn.state), looks, &spawn.entries),
                VarInt(0),
            ),
            SpawnLook::Item(stack) => (
                SyncedEntries::of_kind(KindEntries::Item(stack.clone()), &spawn.entries),
                VarInt(0),
            ),
            SpawnLook::FallingBlock { state, start } => (
                SyncedEntries::of_kind(KindEntries::FallingBlock(*start), &spawn.entries),
                VarInt(i32::from(state.0)),
            ),
            SpawnLook::Custom { data } => (
                SyncedEntries::of_kind(KindEntries::Custom, &spawn.entries),
                VarInt(*data),
            ),
            _ => {
                tracing::warn!("a mob spawn has a look that the codec does not know");
                return;
            }
        };
        self.mobs.insert(
            subject,
            Mob {
                tracking_range: spawn.tracking_range,
                uuid: spawn.uuid,
                spawn_data,
                tracker: MobTracker::new(spawn, entries, tick),
                attributes: SubjectAttributes::with_stored(
                    attribute_bases(spawn.entity_type),
                    Vec::new(),
                ),
            },
        );
    }

    pub(crate) fn set_backlog(&mut self, viewer: ViewerId, backlog: Backlog) {
        match backlog {
            Backlog::Behind => self.behind.insert(viewer),
            Backlog::Clear => self.behind.remove(&viewer),
        };
    }

    pub(crate) fn record(&mut self, subject: EntityId, state: MobState) {
        if let Some(mob) = self.mobs.get_mut(&subject) {
            mob.tracker.record(state);
        }
    }

    pub(crate) fn record_stack(&mut self, subject: EntityId, stack: &WireStack) {
        if let Some(mob) = self.mobs.get_mut(&subject) {
            mob.tracker.record_stack(stack.clone());
        }
    }

    pub(crate) fn record_entries(&mut self, subject: EntityId, entries: &[ReportedEntry]) {
        if let Some(mob) = self.mobs.get_mut(&subject) {
            mob.tracker.record_entries(entries);
        }
    }

    pub(crate) fn record_attribute(&mut self, subject: EntityId, attribute: &AttributeState) {
        if let Some(mob) = self.mobs.get_mut(&subject) {
            mob.attributes.record(attribute);
        }
    }

    pub(crate) fn despawn(&mut self, subject: EntityId) {
        self.mobs.remove(&subject);
    }

    pub(crate) fn tracking_range(&self, subject: EntityId) -> Option<u32> {
        let mob = self.mobs.get(&subject)?;
        Some(mob.tracking_range.0.saturating_mul(BLOCKS_PER_COLUMN))
    }

    pub(crate) fn position(&self, subject: EntityId) -> Option<[f64; 3]> {
        let mob = self.mobs.get(&subject)?;
        Some(mob.tracker.position())
    }

    pub(crate) fn gain(
        &mut self,
        viewer: ViewerId,
        subject: EntityId,
        tick: u64,
        delimiter: &Bytes,
        holds: &mut HoldSet,
        chunks: &mut Vec<Bytes>,
    ) -> Result<()> {
        let Some(mob) = self.mobs.get_mut(&subject) else {
            return Ok(());
        };
        if holds.holders(subject).is_empty() {
            if mob.tracker.is_stale(tick) {
                mob.tracker.restart();
            } else {
                mob.tracker.drop_pending_restarts();
            }
        }
        let id = wire_id(subject);
        let add = record(&mob.tracker.add_entity(id, mob.uuid, mob.spawn_data))?;
        let extras = mob.tracker.spawn_extras(id, &mob.attributes)?;
        chunks.extend([delimiter.clone(), add, extras, delimiter.clone()]);
        holds.insert(viewer, subject);
        if let Some(missed) = self.missed.get_mut(&viewer) {
            missed.remove(&subject);
        }
        Ok(())
    }

    pub(crate) fn lose(&mut self, viewer: ViewerId, subject: EntityId) -> bool {
        if let Some(missed) = self.missed.get_mut(&viewer) {
            missed.remove(&subject);
        }
        self.mobs.contains_key(&subject)
    }

    pub(crate) fn forget(&mut self, viewer: ViewerId) {
        self.behind.remove(&viewer);
        self.missed.remove(&viewer);
    }

    pub(crate) fn finish_tick(&mut self, tick: u64, holds: &HoldSet, delivery: &mut Delivery) {
        let Self {
            mobs,
            scratch,
            behind,
            missed,
        } = self;
        for (subject, holders) in holds.held() {
            let Some(mob) = mobs.get_mut(&subject) else {
                continue;
            };
            scratch.clear();
            if let Err(error) =
                mob.tracker
                    .tick(wire_id(subject), tick, &mut mob.attributes, scratch)
            {
                tracing::warn!("the update of a mob did not encode: {error:#}");
                continue;
            }
            if scratch.is_empty() {
                continue;
            }
            let update = Bytes::copy_from_slice(scratch);
            for &viewer in holders {
                let misses = behind.contains(&viewer)
                    || missed
                        .get(&viewer)
                        .is_some_and(|missed| missed.contains(&subject));
                if misses {
                    missed.entry(viewer).or_default().insert(subject);
                } else {
                    delivery.owe(viewer, update.clone());
                }
            }
        }
        resend_missed(mobs, behind, missed, scratch, delivery);
    }
}

fn resend_missed(
    mobs: &FxHashMap<EntityId, Mob>,
    behind: &BTreeSet<ViewerId>,
    missed: &mut BTreeMap<ViewerId, BTreeSet<EntityId>>,
    scratch: &mut BytesMut,
    delivery: &mut Delivery,
) {
    for (viewer, subjects) in missed.iter_mut() {
        if behind.contains(viewer) {
            continue;
        }
        scratch.clear();
        for _ in 0..RESENDS_PER_TICK {
            let Some(subject) = subjects.pop_first() else {
                break;
            };
            let Some(mob) = mobs.get(&subject) else {
                continue;
            };
            if let Err(error) = mob
                .tracker
                .resend(wire_id(subject), &mob.attributes, scratch)
            {
                tracing::warn!("the state of a mob did not encode: {error:#}");
            }
        }
        if !scratch.is_empty() {
            delivery.owe(*viewer, Bytes::copy_from_slice(scratch));
        }
    }
    missed.retain(|_, subjects| !subjects.is_empty());
}

#[cfg(test)]
mod tests {
    use glam::DVec3;
    use mcrs_engine_tile_delta::ViewerBytes;
    use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
    use mcrs_minecraft_attribute_key::{AttributeModifier, ModifierOperation};
    use mcrs_minecraft_core::BlockStateNumber;
    use mcrs_minecraft_core::Look;
    use mcrs_minecraft_entity_attribute::AttributeSnapshot;
    use mcrs_minecraft_entity_attribute::{AttributeSet, InstanceModifier, ModifierKind};
    use mcrs_minecraft_entity_kind::UpdateInterval;
    use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
    use mcrs_minecraft_protocol_clientbound::clientbound::{
        ClientboundAddEntity, ClientboundEntityPositionSync, ClientboundMoveEntityPos,
        ClientboundSetEntityData, ClientboundUpdateAttributes, PositionPath, VecDelta,
    };
    use mcrs_minecraft_protocol_field::entity::{MetaDataValue, Metadata, MetadataEntry, MobLooks};
    use mcrs_minecraft_protocol_field::{ByteAngle, LpVec3};
    use mcrs_minecraft_resource::ResourceLocation;
    use mcrs_minecraft_wire::Decode;
    use mcrs_voxel::BlockPos;

    use super::*;
    use crate::mob_spawn_fixture::mob_spawn;
    use mcrs_minecraft_pose::Pose;
    use mcrs_minecraft_replication::EntryState;

    const MOB: EntityId = EntityId(8);
    const KEEPS_UP: ViewerId = ViewerId(1);
    const BEHIND: ViewerId = ViewerId(2);

    fn at(x: f64) -> MobState {
        MobState {
            position: DVec3::new(x, -60.0, 0.5),
            on_ground: true,
            health: 10.0,
            ..MobState::default()
        }
    }

    fn sync_at(x: f64) -> Bytes {
        record(&ClientboundEntityPositionSync {
            entity_id: wire_id(MOB),
            position: PositionPath::Linear(at(x).position),
            look: Look {
                yaw: 0.0,
                pitch: 0.0,
            },
            head_yaw: 0.0,
            on_ground: true,
        })
        .unwrap()
    }

    #[derive(Default)]
    struct World {
        mobs: MobTrackers,
        holds: HoldSet,
    }

    impl World {
        fn spawned(state: MobState) -> Self {
            let mut world = Self::default();
            world.mobs.spawn(MOB, &mob_spawn(EntityType::Pig, state), 0);
            world
        }

        fn gain(&mut self, viewer: ViewerId, tick: u64) -> Vec<Bytes> {
            let mut chunks = Vec::new();
            let delimiter = Bytes::new();
            self.mobs
                .gain(viewer, MOB, tick, &delimiter, &mut self.holds, &mut chunks)
                .unwrap();
            chunks
        }

        fn tick(&mut self, tick: u64) -> BTreeMap<ViewerId, Vec<Bytes>> {
            let mut delivery = Delivery::default();
            self.mobs.finish_tick(tick, &self.holds, &mut delivery);
            let mut out = Vec::new();
            delivery.drain(&mut out);
            out.into_iter()
                .map(|ViewerBytes { viewer, chunks }| (viewer, chunks))
                .collect()
        }
    }

    #[test]
    fn the_spawn_bundle_holds_only_the_instances_that_differ_from_the_type() {
        let mut world = World::spawned(at(0.5));
        let data = record(&ClientboundSetEntityData {
            entity_id: wire_id(MOB),
            metadata: Metadata(vec![MetadataEntry {
                index: 9,
                value: MetaDataValue::Float(10.0),
            }]),
        })
        .unwrap();
        assert_eq!(
            world.gain(KEEPS_UP, 0)[2],
            data,
            "a mob of the type sends no update_attributes"
        );

        let bases = attribute_bases(EntityType::Pig).unwrap();
        let mut set = AttributeSet::new();
        set.add_modifier(
            bases,
            Attribute::MovementSpeed,
            InstanceModifier::new(
                "test:slow".parse().unwrap(),
                -0.5,
                ModifierOperation::AddMultipliedTotal,
                ModifierKind::Permanent,
            ),
        )
        .unwrap();
        world.mobs.record_attribute(
            MOB,
            &AttributeState {
                attribute: Attribute::MovementSpeed,
                instance: set.instances().next().cloned(),
            },
        );
        let attributes = record(&ClientboundUpdateAttributes {
            entity_id: wire_id(MOB),
            attributes: vec![AttributeSnapshot {
                attribute: Attribute::MovementSpeed.into(),
                base: 0.25,
                modifiers: vec![AttributeModifier {
                    id: ResourceLocation::new_static("test:slow").unwrap(),
                    amount: -0.5,
                    operation: ModifierOperation::AddMultipliedTotal,
                }],
            }],
        })
        .unwrap();
        assert_eq!(
            world.gain(BEHIND, 0)[2],
            Bytes::from([data, attributes].concat()),
            "the base of the type and the modifier"
        );
    }

    #[test]
    fn fbk_spn_002_the_spawn_of_a_falling_block_carries_its_state_and_start() {
        let mut world = World::default();
        let state = at(0.5);
        let start = BlockPos::new(0, -59, 0);
        let spawn = MobSpawn {
            look: SpawnLook::FallingBlock {
                state: BlockStateNumber(118),
                start,
            },
            ..mob_spawn(EntityType::FallingBlock, state)
        };
        world.mobs.spawn(MOB, &spawn, 0);

        let chunks = world.gain(KEEPS_UP, 0);

        let add = record(&ClientboundAddEntity {
            id: wire_id(MOB),
            uuid: Uuid::nil(),
            kind: EntityType::FallingBlock,
            pos: state.position,
            movement: LpVec3(DVec3::ZERO),
            pitch: ByteAngle::default(),
            yaw: ByteAngle::default(),
            head_yaw: ByteAngle::default(),
            data: VarInt(118),
        })
        .unwrap();
        let data = record(&ClientboundSetEntityData {
            entity_id: wire_id(MOB),
            metadata: Metadata(vec![MetadataEntry {
                index: 8,
                value: MetaDataValue::BlockPos(start),
            }]),
        })
        .unwrap();
        assert_eq!(
            chunks[1..3],
            [add, data],
            "add_entity with the state id, then only the start position"
        );
    }

    fn entry(index: u8, value: i32) -> MetadataEntry<'static> {
        MetadataEntry {
            index,
            value: MetaDataValue::VarInt(VarInt(value)),
        }
    }

    fn reported(entry: MetadataEntry<'static>, restart: bool) -> ReportedEntry {
        ReportedEntry {
            entry,
            state: EntryState::Set,
            restart,
        }
    }

    fn component(entry: MetadataEntry<'static>, state: EntryState) -> ReportedEntry {
        ReportedEntry {
            entry,
            state,
            restart: false,
        }
    }

    fn data(entries: Vec<MetadataEntry<'static>>) -> Bytes {
        record(&ClientboundSetEntityData {
            entity_id: wire_id(MOB),
            metadata: Metadata(entries),
        })
        .unwrap()
    }

    fn health(health: f32) -> MetadataEntry<'static> {
        MetadataEntry {
            index: 9,
            value: MetaDataValue::Float(health),
        }
    }

    #[test]
    fn trk_spn_001_the_bundle_of_a_mob_orders_its_components_its_health_and_its_looks() {
        let mut world = World::default();
        let spawn = MobSpawn {
            look: SpawnLook::Mob(MobLooks {
                no_ai: true,
                left_handed: false,
                type_entries: vec![entry(19, 1), entry(18, 2)],
            }),
            entries: vec![reported(entry(2, 3), false), reported(entry(19, 4), false)],
            ..mob_spawn(EntityType::Pig, at(0.5))
        };
        world.mobs.spawn(MOB, &spawn, 0);

        assert_eq!(
            world.gain(KEEPS_UP, 0)[2],
            data(vec![
                entry(2, 3),
                health(10.0),
                MetadataEntry {
                    index: 15,
                    value: MetaDataValue::Byte(1),
                },
                entry(18, 2),
                entry(19, 4),
            ]),
            "one entry for each index, and a component wins over the look"
        );
    }

    #[test]
    fn trk_data_005_a_mob_sends_only_the_changed_entries_and_a_late_viewer_gets_all() {
        let mut world = World::default();
        let spawn = MobSpawn {
            entries: vec![reported(entry(0, 64), false)],
            ..mob_spawn(EntityType::Pig, at(0.5))
        };
        world.mobs.spawn(MOB, &spawn, 0);
        world.gain(KEEPS_UP, 0);
        world.tick(0);
        world.tick(1);

        world
            .mobs
            .record_entries(MOB, &[reported(entry(2, 1), false)]);
        let sent = world.tick(2).remove(&KEEPS_UP).unwrap();
        assert!(
            sent[0].ends_with(&data(vec![entry(2, 1)])),
            "the change does not wait for the interval of three ticks"
        );

        world.mobs.record(
            MOB,
            MobState {
                health: 4.0,
                ..at(0.5)
            },
        );
        world
            .mobs
            .record_entries(MOB, &[reported(entry(2, 1), false)]);
        let sent = world.tick(4).remove(&KEEPS_UP).unwrap();
        assert!(
            sent[0].ends_with(&data(vec![health(4.0)])),
            "an equal entry does not go again"
        );
        assert!(world.tick(5).is_empty(), "nothing is left to send");

        assert_eq!(
            world.gain(BEHIND, 5)[2],
            data(vec![entry(0, 64), entry(2, 1), health(4.0)]),
            "the bundle of a late viewer"
        );
    }

    #[test]
    fn a_component_wins_over_the_value_of_the_engine_until_it_is_removed() {
        let cases = [
            (EntryState::Set, health(3.0), health(1.0)),
            (EntryState::Default, health(1.0), health(1.0)),
            (EntryState::Set, entry(19, 4), entry(19, 0)),
            (EntryState::Default, entry(19, 0), entry(19, 0)),
        ];
        for (state, shown, default) in cases {
            let case = format!("{state:?} {shown:?}");
            let covered = |own_health| {
                let own = [health(own_health), entry(19, 7)];
                let covered = own.map(|own| {
                    if own.index == shown.index {
                        shown.clone()
                    } else {
                        own
                    }
                });
                data(
                    covered
                        .into_iter()
                        .filter(|entry| *entry != self::entry(19, 0))
                        .collect(),
                )
            };
            let mut world = World::default();
            let spawn = MobSpawn {
                look: SpawnLook::Mob(MobLooks {
                    type_entries: vec![entry(19, 7)],
                    ..MobLooks::default()
                }),
                entries: vec![component(shown.clone(), state)],
                ..mob_spawn(EntityType::Pig, at(0.5))
            };
            world.mobs.spawn(MOB, &spawn, 0);
            assert_eq!(world.gain(KEEPS_UP, 0)[2], covered(10.0), "{case}: spawn");
            world.tick(0);

            world.mobs.record(
                MOB,
                MobState {
                    health: 4.0,
                    ..at(0.5)
                },
            );
            assert_eq!(
                world.tick(1).is_empty(),
                shown.index == 9,
                "{case}: only a hidden health stays on the server"
            );
            assert_eq!(world.gain(BEHIND, 1)[2], covered(4.0), "{case}: later");
            world.holds.remove(BEHIND, MOB);

            world
                .mobs
                .record_entries(MOB, &[component(default, EntryState::Removed)]);
            let sent = world.tick(2).remove(&KEEPS_UP).unwrap();
            let own = [health(4.0), entry(19, 7)];
            let returned = own.iter().filter(|own| own.index == shown.index);
            assert!(
                sent[0].ends_with(&data(returned.cloned().collect())),
                "{case}: the value of the engine is back"
            );
            assert_eq!(
                world.gain(BEHIND, 2)[2],
                data(own.to_vec()),
                "{case}: later, after the removal"
            );
        }
    }

    #[test]
    fn trk_spn_001_a_component_at_the_default_hides_the_pose_of_a_dying_mob_and_the_start() {
        let standing = MetadataEntry {
            index: 6,
            value: MetaDataValue::Pose(Pose::Standing),
        };
        let dying = MobSpawn {
            entries: vec![component(standing, EntryState::Default)],
            ..mob_spawn(
                EntityType::Pig,
                MobState {
                    health: 0.0,
                    dying: true,
                    ..at(0.5)
                },
            )
        };
        let mut world = World::default();
        world.mobs.spawn(MOB, &dying, 0);
        assert_eq!(world.gain(KEEPS_UP, 0)[2], data(vec![health(0.0)]));

        let no_start = MetadataEntry {
            index: 8,
            value: MetaDataValue::BlockPos(BlockPos::new(0, 0, 0)),
        };
        let falling = MobSpawn {
            look: SpawnLook::FallingBlock {
                state: BlockStateNumber(118),
                start: BlockPos::new(0, -59, 0),
            },
            entries: vec![component(no_start, EntryState::Default)],
            ..mob_spawn(EntityType::FallingBlock, at(0.5))
        };
        let mut world = World::default();
        world.mobs.spawn(MOB, &falling, 0);
        assert_eq!(world.gain(KEEPS_UP, 0)[2], Bytes::new());
    }

    #[test]
    fn a_removed_component_sends_its_default_also_to_a_viewer_that_was_behind() {
        let mut world = World::default();
        let spawn = MobSpawn {
            entries: vec![reported(entry(0, 64), false)],
            ..mob_spawn(EntityType::Pig, at(0.5))
        };
        world.mobs.spawn(MOB, &spawn, 0);
        world.gain(KEEPS_UP, 0);
        world.gain(BEHIND, 0);
        world.tick(0);
        world.mobs.set_backlog(BEHIND, Backlog::Behind);

        world
            .mobs
            .record_entries(MOB, &[component(entry(0, 0), EntryState::Removed)]);
        let sent = world.tick(1).remove(&KEEPS_UP).unwrap();
        assert!(sent[0].ends_with(&data(vec![entry(0, 0)])));

        world.mobs.set_backlog(BEHIND, Backlog::Clear);
        let resent = world.tick(2).remove(&BEHIND).unwrap();
        let standing = MetadataEntry {
            index: 6,
            value: MetaDataValue::Pose(Pose::Standing),
        };
        assert!(
            resent[0].ends_with(&data(vec![entry(0, 0), standing, health(10.0)])),
            "the state of a viewer that missed the removal"
        );
        let late = ViewerId(3);
        assert_eq!(
            world.gain(late, 2)[2],
            data(vec![health(10.0)]),
            "TRK-SPN-001: the bundle has no entry at its default"
        );
    }

    #[test]
    fn trk_data_005_a_component_at_the_default_changes_nothing_without_a_value_of_the_engine() {
        let mut world = World::spawned(at(0.5));
        world.gain(KEEPS_UP, 0);
        world.tick(0);

        for state in [EntryState::Default, EntryState::Removed] {
            world
                .mobs
                .record_entries(MOB, &[component(entry(0, 0), state)]);
            assert!(world.tick(1).is_empty(), "{state:?}");
        }
    }

    #[test]
    fn trk_data_005_a_mob_that_stops_dying_stands_again() {
        let dying = MobState {
            health: 0.0,
            dying: true,
            ..at(0.5)
        };
        let mut world = World::spawned(dying);
        world.gain(KEEPS_UP, 0);
        world.tick(0);

        world.mobs.record(MOB, at(0.5));

        let sent = world.tick(1).remove(&KEEPS_UP).unwrap();
        let standing = MetadataEntry {
            index: 6,
            value: MetaDataValue::Pose(Pose::Standing),
        };
        assert!(sent[0].ends_with(&data(vec![standing, health(10.0)])));
    }

    #[test]
    fn a_changed_entry_of_an_item_goes_beside_its_stack() {
        let mut world = World::default();
        let stack = WireStack::decode(&mut &[3, 1, 0, 0][..]).unwrap();
        let spawn = MobSpawn {
            look: SpawnLook::Item(stack.clone()),
            ..mob_spawn(EntityType::Item, at(0.5))
        };
        world.mobs.spawn(MOB, &spawn, 0);
        world.gain(KEEPS_UP, 0);
        world.tick(0);

        world
            .mobs
            .record_entries(MOB, &[reported(entry(2, 1), false)]);
        assert_eq!(
            world.tick(1),
            BTreeMap::from([(KEEPS_UP, vec![data(vec![entry(2, 1)])])])
        );
        assert_eq!(
            world.gain(BEHIND, 1)[2],
            data(vec![
                entry(2, 1),
                MetadataEntry {
                    index: 8,
                    value: MetaDataValue::Slot(stack),
                },
            ])
        );
    }

    #[test]
    fn a_still_kind_with_no_interval_sends_only_what_changes() {
        let data = record(&ClientboundSetEntityData {
            entity_id: wire_id(MOB),
            metadata: Metadata(vec![entry(8, 1)]),
        })
        .unwrap();
        let moved = record(&ClientboundMoveEntityPos {
            entity_id: wire_id(MOB),
            delta: VecDelta::Linear([4096, 0, 0]),
            on_ground: true,
        })
        .unwrap();
        let cases = [
            ("an equal entry", Some(false), 0.5, None),
            ("an equal restart entry", Some(true), 0.5, Some(data)),
            ("a new position", None, 1.5, Some(moved)),
        ];
        for (case, restart, x, sent) in cases {
            let mut world = World::default();
            let spawn = MobSpawn {
                update_interval: UpdateInterval::Never,
                look: SpawnLook::Custom { data: 0 },
                entries: vec![reported(entry(8, 1), true)],
                ..mob_spawn(EntityType::ItemFrame, at(0.5))
            };
            world.mobs.spawn(MOB, &spawn, 0);
            world.gain(KEEPS_UP, 0);
            assert!(world.tick(0).is_empty(), "{case}: nothing changed yet");

            if let Some(restart) = restart {
                world
                    .mobs
                    .record_entries(MOB, &[reported(entry(8, 1), restart)]);
            }
            world.mobs.record(MOB, at(x));

            let sent = sent.map(|packet| BTreeMap::from([(KEEPS_UP, vec![packet])]));
            assert_eq!(world.tick(1), sent.unwrap_or_default(), "{case}");
            assert!(world.tick(2).is_empty(), "{case}: sent once");
        }
    }

    #[test]
    fn a_custom_kind_spawns_with_its_data_and_sends_a_changed_entry_once() {
        let mut world = World::default();
        let state = at(0.5);
        let spawn = MobSpawn {
            look: SpawnLook::Custom { data: 7 },
            entries: vec![reported(entry(9, 2), false), reported(entry(8, 1), false)],
            ..mob_spawn(EntityType::Item, state)
        };
        world.mobs.spawn(MOB, &spawn, 0);

        let chunks = world.gain(KEEPS_UP, 0);
        world.tick(0);

        let add = record(&ClientboundAddEntity {
            id: wire_id(MOB),
            uuid: Uuid::nil(),
            kind: EntityType::Item,
            pos: state.position,
            movement: LpVec3(DVec3::ZERO),
            pitch: ByteAngle::default(),
            yaw: ByteAngle::default(),
            head_yaw: ByteAngle::default(),
            data: VarInt(7),
        })
        .unwrap();
        let data = |entries| {
            record(&ClientboundSetEntityData {
                entity_id: wire_id(MOB),
                metadata: Metadata(entries),
            })
            .unwrap()
        };
        assert_eq!(
            chunks[1..3],
            [add, data(vec![entry(8, 1), entry(9, 2)])],
            "add_entity with the data value, then the entries in the order of the indices"
        );

        world.mobs.record_entries(
            MOB,
            &[reported(entry(8, 1), false), reported(entry(9, 5), false)],
        );
        assert_eq!(
            world.tick(1).get(&KEEPS_UP),
            Some(&vec![data(vec![entry(9, 5)])]),
            "only the entry that changed"
        );
        assert!(world.tick(2).is_empty(), "the entry goes once");
    }

    #[test]
    fn lagging_viewer_misses_moves_then_gets_the_held_state() {
        let mut world = World::spawned(at(0.5));
        for viewer in [KEEPS_UP, BEHIND] {
            world.gain(viewer, 0);
        }
        world.tick(0);

        world.mobs.set_backlog(BEHIND, Backlog::Behind);
        let mut moves = 0;
        for (step, now) in (1..=6).enumerate() {
            world.mobs.record(MOB, at(0.5 + 0.2 * (step + 1) as f64));
            let owed = world.tick(now);
            assert!(!owed.contains_key(&BEHIND), "no move while behind");
            moves += owed.get(&KEEPS_UP).map_or(0, Vec::len);
        }
        assert!(moves > 0, "the other viewer keeps getting the moves");

        world.mobs.set_backlog(BEHIND, Backlog::Clear);
        let owed = world.tick(7);
        let resent = owed.get(&BEHIND).and_then(|chunks| chunks.first()).unwrap();
        assert!(
            resent.starts_with(&sync_at(0.5 + 0.2 * 6.0)),
            "the latest state that the other viewer holds, as an absolute position"
        );
        assert!(!world.tick(8).contains_key(&BEHIND), "sent once");
    }

    #[test]
    fn a_mob_that_leaves_while_a_viewer_is_behind_is_not_resent() {
        let mut world = World::spawned(at(0.5));
        world.gain(BEHIND, 0);
        world.tick(0);
        world.mobs.set_backlog(BEHIND, Backlog::Behind);
        world.mobs.record(MOB, at(2.5));
        world.tick(3);

        world.mobs.despawn(MOB);
        world.mobs.set_backlog(BEHIND, Backlog::Clear);

        assert!(
            !world.tick(4).contains_key(&BEHIND),
            "the state of a mob that left is not resent"
        );
    }

    #[test]
    fn the_first_viewer_after_a_gap_gets_the_latest_state_in_the_spawn() {
        let mut world = World::spawned(at(0.5));
        world.gain(KEEPS_UP, 0);
        world.tick(0);
        world.holds.remove(KEEPS_UP, MOB);
        world.mobs.lose(KEEPS_UP, MOB);
        for now in 1..10_u32 {
            world.mobs.record(MOB, at(0.5 + f64::from(now)));
            world.tick(u64::from(now));
        }

        world.gain(BEHIND, 10);

        let add = world.mobs.mobs[&MOB]
            .tracker
            .add_entity(wire_id(MOB), Uuid::nil(), VarInt(0));
        assert_eq!(
            add.pos,
            at(9.5).position,
            "the spawn shows the last state, not the one that no client received"
        );
    }
}
