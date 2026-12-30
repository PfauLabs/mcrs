use std::collections::VecDeque;
use std::mem;

use bevy_ecs::entity::Entity;
use bevy_tasks::{AsyncComputeTaskPool, Task};
use mcrs_engine_link::{InFlight, Link, Placement, Stage, Step, TaskOutcome};
use mcrs_engine_muxer::{MuxerInput, Muxers};
use mcrs_engine_tile_delta::WorldOutput;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_network::PoolWork;
use mcrs_minecraft_numeric::scratch_capacity;
use mcrs_minecraft_protocol::CompressionThreshold;
use mcrs_minecraft_replication_codec::EntityCodec;
use rustc_hash::FxHashSet;

use crate::column_packing::{MeasuredPack, PackJob, job_count};
use crate::column_views::{ColumnViews, DimColumns, DimRequests, Publication, UnpackedColumns};
use crate::edge_stats::EdgeStats;
use mcrs_minecraft_engine_bridge::{SceneryRelease, SceneryReport};
use mcrs_minecraft_engine_bus::OutboundPlayerPacket;
use mcrs_minecraft_engine_connection::TickWake;

pub enum MuxerCall {
    Dim {
        dim: Entity,
        columns: DimColumns,
    },
    Acknowledge {
        session: PlayerSession,
        desired_columns_per_tick: f32,
    },
    Scenery(Vec<(PlayerSession, SceneryReport)>),
    AcknowledgeScenery {
        session: PlayerSession,
        ping: i32,
    },
    CloseDim {
        dim: Entity,
    },
    Send {
        blocked: FxHashSet<PlayerSession>,
    },
    Flush,
    Measure,
    Entities(MuxerInput<EntityCodec>),
}

pub enum MuxerOutput {
    Packets(Vec<OutboundPlayerPacket>),
    Requests(DimRequests),
    Scenery(Vec<SceneryRelease>),
    Entities(WorldOutput),
    Stats(EdgeStats),
    Packs(Vec<PoolWork>),
    TicksSent(u32),
}

struct DueColumns {
    blocked: FxHashSet<PlayerSession>,
    ticks: u32,
}

pub struct MuxerStage {
    views: ColumnViews,
    threshold: CompressionThreshold,
    placement: Placement,
    packs: InFlight<Vec<Publication>, Task<()>>,
    ended_packs: Vec<PoolWork>,
    due: Option<DueColumns>,
    entities: Muxers<EntityCodec>,
    calls: VecDeque<MuxerCall>,
    most_calls: usize,
    waiting_ticks: u32,
    is_tick_started: bool,
    is_dim_applied: bool,
    views_out: Vec<OutboundPlayerPacket>,
    changes_out: Vec<OutboundPlayerPacket>,
}

impl MuxerStage {
    pub(crate) fn link(
        threshold: CompressionThreshold,
        placement: Placement,
        wake: &TickWake,
    ) -> Link<Self> {
        let stage = Self::new(threshold, placement);
        Link::new_with_wake(stage, placement, wake.muxer_waker())
    }

    fn new(threshold: CompressionThreshold, placement: Placement) -> Self {
        Self {
            views: ColumnViews::default(),
            threshold,
            placement,
            packs: InFlight::default(),
            ended_packs: Vec::new(),
            due: None,
            entities: Muxers::default(),
            calls: VecDeque::new(),
            most_calls: 0,
            waiting_ticks: 0,
            is_tick_started: false,
            is_dim_applied: false,
            views_out: Vec::new(),
            changes_out: Vec::new(),
        }
    }

    #[cfg(feature = "world-access")]
    #[must_use]
    pub fn views(&self) -> &ColumnViews {
        &self.views
    }

    fn apply(&mut self, call: MuxerCall, step: &mut Step<'_, Self>) {
        match call {
            MuxerCall::Dim { dim, columns } => {
                let unpacked = self.views.take_dim(dim, columns, &mut self.views_out);
                self.is_dim_applied = true;
                self.pack(unpacked, step);
            }
            MuxerCall::Acknowledge {
                session,
                desired_columns_per_tick,
            } => self
                .views
                .acknowledge_batch(session, desired_columns_per_tick),
            MuxerCall::Scenery(reports) => {
                for (session, report) in reports {
                    self.views.take_report(session, report);
                }
            }
            MuxerCall::AcknowledgeScenery { session, ping } => {
                self.views.acknowledge_scenery(session, ping);
            }
            MuxerCall::CloseDim { dim } => self.views.close_dim(dim),
            MuxerCall::Send { blocked } => {
                self.waiting_ticks = self.waiting_ticks.saturating_sub(1);
                self.send(blocked, 1, step);
            }
            MuxerCall::Flush => {
                self.end_changes();
                self.send_due();
                self.flush_outputs(step);
            }
            MuxerCall::Measure => step.emit(MuxerOutput::Stats(self.views.stats())),
            MuxerCall::Entities(input) => self.entities.apply(input),
        }
    }

    fn pack(&mut self, unpacked: UnpackedColumns, step: &mut Step<'_, Self>) {
        let UnpackedColumns {
            publications,
            packets,
        } = unpacked;
        if packets.is_empty() {
            return;
        }
        let pool = match self.placement {
            Placement::Inline => None,
            _ => AsyncComputeTaskPool::try_get(),
        };
        let Some(pool) = pool else {
            let packed = PackJob::new(packets, self.threshold).run();
            self.take_packed(publications, packed);
            return;
        };
        let mut jobs_left = job_count(packets.len(), pool.thread_num());
        let mut packets = packets.into_iter();
        let mut publications = publications.into_iter();
        while let Some(columns) = packets.len().checked_div(jobs_left) {
            jobs_left = jobs_left.saturating_sub(1);
            let packets = packets.by_ref().take(columns).collect();
            let publications = publications.by_ref().take(columns).collect();
            let job = PackJob::new(packets, self.threshold);
            let end = step.begin_task();
            let id = end.id();
            let task = pool.spawn(async move { end.finish(job.run()) });
            self.packs.push(id, publications, task);
        }
    }

    fn take_packed(&mut self, publications: Vec<Publication>, (packets, work): MeasuredPack) {
        self.ended_packs.push(work);
        self.views.take_packed(publications, packets);
    }

    fn end_changes(&mut self) {
        self.views.take_changes(&mut self.changes_out);
        self.is_dim_applied = false;
    }

    fn send_due(&mut self) {
        if let Some(DueColumns { blocked, ticks }) = self.due.take() {
            self.views.send(&blocked, ticks, &mut self.views_out);
        }
    }

    fn send(&mut self, blocked: FxHashSet<PlayerSession>, ticks: u32, step: &mut Step<'_, Self>) {
        self.end_changes();
        if let Some(DueColumns { ticks, .. }) = self.due.take() {
            self.views.send(&blocked, ticks, &mut self.views_out);
        }
        self.views.begin_ticks(&blocked, ticks);
        self.due = Some(DueColumns { blocked, ticks });
        if self.packs.is_empty() {
            self.send_due();
        }
        self.flush_outputs(step);
        step.emit(MuxerOutput::TicksSent(ticks));
        self.release_calls();
    }

    fn release_calls(&mut self) {
        let kept = scratch_capacity(self.most_calls, self.calls.capacity());
        self.calls.shrink_to(kept);
        self.most_calls = self.calls.len();
    }

    fn send_packed(&mut self, step: &mut Step<'_, Self>) {
        if self.due.is_some() && self.packs.is_empty() && !self.is_dim_applied {
            self.send_due();
            self.flush_packets(step);
            self.flush_reports(step);
        }
    }

    fn merge_waiting_ticks(&mut self, step: &mut Step<'_, Self>) {
        let ticks = self.waiting_ticks;
        while let Some(call) = self.calls.pop_front() {
            match call {
                MuxerCall::Send { blocked } => {
                    self.waiting_ticks = self.waiting_ticks.saturating_sub(1);
                    if self.waiting_ticks == 0 {
                        self.send(blocked, ticks, step);
                        return;
                    }
                }
                MuxerCall::Flush => {}
                MuxerCall::Entities(input) => self.entities.merge(input),
                call => self.apply(call, step),
            }
        }
    }

    fn flush_outputs(&mut self, step: &mut Step<'_, Self>) {
        self.flush_packets(step);
        for output in self.entities.take_output() {
            step.emit(MuxerOutput::Entities(output));
        }
        if !self.changes_out.is_empty() {
            step.emit(MuxerOutput::Packets(mem::take(&mut self.changes_out)));
        }
        self.flush_reports(step);
    }

    fn flush_packets(&mut self, step: &mut Step<'_, Self>) {
        if !self.views_out.is_empty() {
            step.emit(MuxerOutput::Packets(mem::take(&mut self.views_out)));
        }
    }

    fn flush_reports(&mut self, step: &mut Step<'_, Self>) {
        let releases = self.views.take_releases();
        if !releases.is_empty() {
            step.emit(MuxerOutput::Scenery(releases));
        }
        for requests in self.views.take_requests() {
            step.emit(MuxerOutput::Requests(requests));
        }
        if !self.ended_packs.is_empty() {
            step.emit(MuxerOutput::Packs(mem::take(&mut self.ended_packs)));
        }
    }
}

impl Stage for MuxerStage {
    const NAME: &'static str = "muxer";

    type Input = MuxerCall;
    type Output = MuxerOutput;
    type TaskOutput = MeasuredPack;

    fn receive(&mut self, call: Self::Input) {
        if matches!(call, MuxerCall::Send { .. }) {
            self.waiting_ticks = self.waiting_ticks.saturating_add(1);
        }
        self.calls.push_back(call);
        self.most_calls = self.most_calls.max(self.calls.len());
    }

    fn finish(&mut self, outcome: TaskOutcome<MeasuredPack>) {
        let Some(publications) = self.packs.retire(outcome.id()) else {
            return;
        };
        match outcome {
            TaskOutcome::Finished { output, .. } => self.take_packed(publications, output),
            TaskOutcome::Dropped { .. } => {
                tracing::error!(
                    columns = publications.len(),
                    "a pack of columns ended without its result"
                );
                self.views.take_packed(publications, Vec::new());
            }
        }
    }

    fn step(&mut self, step: &mut Step<'_, Self>) {
        self.send_packed(step);
        if self.waiting_ticks > 1 && !self.is_tick_started {
            self.merge_waiting_ticks(step);
            return;
        }
        while let Some(call) = self.calls.pop_front() {
            let ends_tick = matches!(call, MuxerCall::Send { .. } | MuxerCall::Flush);
            self.apply(call, step);
            self.is_tick_started = !ends_tick;
            if ends_tick {
                break;
            }
        }
    }

    fn has_work(&self) -> bool {
        !self.calls.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::column_views::tests::{packed, version};
    use std::num::NonZeroU32;
    use std::sync::mpsc::{Sender, channel};

    use bevy_ecs::world::World as EcsWorld;
    use bevy_math::DVec3;
    use bevy_tasks::{TaskPoolBuilder, block_on};
    use mcrs_engine_link::InlineEnd;
    use mcrs_engine_muxer::View;
    use mcrs_engine_tile_delta::{
        EntityEvent, SubjectEvent, TileDelta, TileDeltas, ViewerId, ViewerPart, WorldId,
    };
    use mcrs_minecraft_engine_session::ChunkTrackingView;
    use mcrs_minecraft_entity_key::{EntityId, TileKey};
    use mcrs_minecraft_protocol::uuid::Uuid;
    use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundBlockUpdate;
    use mcrs_minecraft_protocol_field::Hand;
    use mcrs_minecraft_protocol_field::SwingAnimationKind;
    use mcrs_minecraft_replication::{EntryBytes, PlayerData, PlayerSpawn, Pose, Recipients};
    use mcrs_voxel::{BlockPos, ColumnPos};

    use mcrs_minecraft_engine_bus::{
        ColumnAudience, ColumnChange, ColumnRequest, PacketPayload, PlayerView, SubscriptionId,
    };

    fn wanted_subscription(outputs: &[MuxerOutput], column: ColumnPos) -> Option<SubscriptionId> {
        outputs
            .iter()
            .filter_map(|output| match output {
                MuxerOutput::Requests(wanted) => Some(&wanted.requests),
                _ => None,
            })
            .flatten()
            .find_map(|request| match request {
                ColumnRequest::Want {
                    column: wanted,
                    subscription,
                } if *wanted == column => Some(*subscription),
                _ => None,
            })
    }

    fn inline_stage() -> MuxerStage {
        MuxerStage::new(CompressionThreshold::default(), Placement::Inline)
    }

    fn test_link(placement: Placement) -> Link<MuxerStage> {
        MuxerStage::link(
            CompressionThreshold::default(),
            placement,
            &TickWake::default(),
        )
    }

    fn setup_muxer(placement: Placement) -> (Entity, ColumnPos, Link<MuxerStage>) {
        let mut world = EcsWorld::new();
        let dim = world.spawn_empty().id();
        let world_id = WorldId(0);
        let observer_viewer = ViewerId(2);
        let actor_viewer = ViewerId(1);
        let column = ColumnPos::new(0, 0);
        let mut link = test_link(placement);

        link.send(MuxerCall::Entities(MuxerInput::Open {
            world: world_id,
            tile_width: NonZeroU32::new(16).expect("nonzero width"),
        }));
        link.send(look_at(dim, 0));
        link.send(send());
        block_on(link.answered());
        let outputs: Vec<_> = link.outputs().collect();
        let subscription =
            wanted_subscription(&outputs, column).expect("the observer wants the column");

        link.send(publish(dim, column, subscription, b"chunk"));
        link.send(MuxerCall::Entities(MuxerInput::Subscribe {
            world: world_id,
            viewer: observer_viewer,
            view: View {
                center: TileKey::new(0, 0, 0),
                radius: 2,
                subject: None,
            },
        }));
        link.send(MuxerCall::Entities(MuxerInput::Publish {
            world: world_id,
            deltas: TileDeltas {
                tick: 0,
                tiles: vec![TileDelta {
                    tile: TileKey::new(0, 0, 0),
                    events: vec![SubjectEvent {
                        subject: EntityId(1),
                        event: EntityEvent::Spawn(
                            PlayerData::Spawn(PlayerSpawn {
                                viewer: actor_viewer,
                                uuid: Uuid::from_u128(1),
                                pose: Pose {
                                    position: DVec3::new(0.5, 64.0, 0.5),
                                    look: <_>::default(),
                                },
                                spawn_profile: None,
                                held: EntryBytes::default(),
                            })
                            .into(),
                        ),
                    }],
                }],
            },
        }));
        link.send(send());
        block_on(link.answered());
        let _: Vec<_> = link.outputs().collect();
        (dim, column, link)
    }

    fn swing_delta(tick: u64) -> MuxerCall {
        MuxerCall::Entities(MuxerInput::Publish {
            world: WorldId(0),
            deltas: TileDeltas {
                tick,
                tiles: vec![TileDelta {
                    tile: TileKey::new(0, 0, 0),
                    events: vec![SubjectEvent {
                        subject: EntityId(1),
                        event: EntityEvent::Data(
                            PlayerData::Swing {
                                hand: Hand::Main,
                                animation: SwingAnimationKind::Whack,
                                duration: 6,
                                recipients: Recipients::Observers,
                            }
                            .into(),
                        ),
                    }],
                }],
            },
        })
    }

    fn block_change(dim: Entity, column: ColumnPos) -> MuxerCall {
        MuxerCall::Dim {
            dim,
            columns: DimColumns {
                changes: vec![ColumnChange {
                    column,
                    payload: PacketPayload::BlockUpdate(ClientboundBlockUpdate {
                        block_pos: BlockPos::new(1, 64, 1),
                        block_state_id: mcrs_minecraft_wire::BlockStateNumber(1),
                    }),
                    audience: ColumnAudience::Everyone,
                }],
                ..DimColumns::default()
            },
        }
    }

    fn look_at(dim: Entity, column: i32) -> MuxerCall {
        MuxerCall::Dim {
            dim,
            columns: DimColumns {
                views: vec![PlayerView {
                    session: PlayerSession(2),
                    view: Some(ChunkTrackingView::new(ColumnPos::new(column, 0), 1, 1)),
                }],
                ..DimColumns::default()
            },
        }
    }

    fn send() -> MuxerCall {
        MuxerCall::Send {
            blocked: FxHashSet::default(),
        }
    }

    fn sent_ticks(outputs: &[MuxerOutput]) -> Vec<u32> {
        outputs
            .iter()
            .filter_map(|output| match output {
                MuxerOutput::TicksSent(ticks) => Some(*ticks),
                _ => None,
            })
            .collect()
    }

    fn output_kinds(outputs: &[MuxerOutput]) -> Vec<&'static str> {
        outputs
            .iter()
            .filter_map(|out| match out {
                MuxerOutput::Entities(_) => Some("entities"),
                MuxerOutput::Stats(_) => Some("stats"),
                MuxerOutput::Packets(packets)
                    if packets
                        .iter()
                        .any(|packet| matches!(packet.data, PacketPayload::BlockUpdate(_))) =>
                {
                    Some("block_update")
                }
                MuxerOutput::Packets(packets)
                    if packets
                        .iter()
                        .any(|packet| matches!(packet.data, PacketPayload::ChunkUnload(_))) =>
                {
                    Some("chunk_unload")
                }
                MuxerOutput::Packets(packets)
                    if packets.iter().any(|packet| {
                        matches!(packet.data, PacketPayload::SetChunkCacheCenter(_))
                    }) =>
                {
                    Some("cache_center")
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn entity_replication_precedes_block_updates_in_same_tick() {
        let (dim, column, mut link) = setup_muxer(Placement::Inline);

        link.send(block_change(dim, column));
        link.send(swing_delta(1));
        link.send(send());
        let mut outputs: Vec<MuxerOutput> = link.outputs().collect();
        link.send(look_at(dim, 10));
        link.send(send());
        outputs.extend(link.outputs());
        assert_eq!(
            output_kinds(&outputs),
            ["entities", "block_update", "chunk_unload"]
        );
    }

    #[test]
    fn a_step_merges_the_waiting_ticks_and_then_applies_the_calls_after_them() {
        let dim = EcsWorld::new().spawn_empty().id();
        let mut stage = inline_stage();
        for call in [
            look_at(dim, 0),
            send(),
            look_at(dim, 5),
            send(),
            look_at(dim, 9),
            send(),
            MuxerCall::Measure,
        ] {
            stage.receive(call);
        }

        let mut end = InlineEnd::new();
        let steps = [(); 2].map(|()| {
            let outputs: Vec<MuxerOutput> = end.step(&mut stage).collect();
            (
                output_kinds(&outputs),
                sent_ticks(&outputs),
                stage.is_idle(),
            )
        });

        assert_eq!(
            steps,
            [
                (vec!["cache_center"], vec![3], false),
                (vec!["stats"], vec![], true),
            ]
        );
    }

    fn entity_bytes(outputs: &[MuxerOutput]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for output in outputs {
            let MuxerOutput::Entities(WorldOutput { batch, viewers }) = output else {
                continue;
            };
            for sent in viewers {
                match &sent.part {
                    ViewerPart::Picks(picks) => {
                        for &row in batch.picks(picks) {
                            bytes.extend_from_slice(batch.table.row(row));
                        }
                    }
                    ViewerPart::Chunks(chunks) => chunks
                        .iter()
                        .for_each(|chunk| bytes.extend_from_slice(chunk)),
                }
            }
        }
        bytes
    }

    #[test]
    fn a_tick_that_a_step_applied_in_part_ends_before_the_ticks_after_it_merge() {
        let (dim, column, mut link) = setup_muxer(Placement::Inline);
        link.send(swing_delta(1));
        link.send(send());
        let one_swing = entity_bytes(&link.outputs().collect::<Vec<_>>());
        assert!(!one_swing.is_empty());

        link.send(swing_delta(2));
        link.send(block_change(dim, column));
        assert_eq!(link.outputs().count(), 0);

        for call in [
            send(),
            swing_delta(3),
            block_change(dim, column),
            send(),
            swing_delta(4),
            look_at(dim, 10),
            send(),
        ] {
            link.send(call);
        }
        let outputs: Vec<MuxerOutput> = link.outputs().collect();

        assert_eq!(
            (output_kinds(&outputs), sent_ticks(&outputs)),
            (
                vec!["entities", "block_update", "chunk_unload", "entities"],
                vec![1, 2]
            ),
            "the viewer left the column before the merged output, so it gets no change of it"
        );
        assert_eq!(entity_bytes(&outputs), one_swing.repeat(3));
    }

    #[test]
    fn views_entities_and_changes_keep_order_across_threaded_steps() {
        let (dim, column, mut link) = setup_muxer(Placement::Thread);

        link.send(swing_delta(1));
        block_on(link.answered());
        link.send(MuxerCall::Dim {
            dim,
            columns: DimColumns {
                views: vec![PlayerView {
                    session: PlayerSession(2),
                    view: Some(ChunkTrackingView::new(ColumnPos::new(1, 0), 1, 1)),
                }],
                changes: vec![ColumnChange {
                    column,
                    payload: PacketPayload::BlockUpdate(ClientboundBlockUpdate {
                        block_pos: BlockPos::new(1, 64, 1),
                        block_state_id: mcrs_minecraft_wire::BlockStateNumber(1),
                    }),
                    audience: ColumnAudience::Everyone,
                }],
                ..DimColumns::default()
            },
        });
        block_on(link.answered());
        assert!(
            link.outputs().next().is_none(),
            "outputs stay buffered until an explicit Send or Flush batch boundary"
        );

        link.send(send());
        block_on(link.answered());

        let outputs: Vec<MuxerOutput> = link.outputs().collect();
        assert_eq!(
            output_kinds(&outputs),
            ["cache_center", "entities", "block_update"]
        );
    }

    fn closed_pool() -> Sender<()> {
        let pool =
            AsyncComputeTaskPool::get_or_init(|| TaskPoolBuilder::new().num_threads(1).build());
        let (open, opened) = channel::<()>();
        pool.spawn(async move {
            let _ = opened.recv();
        })
        .detach();
        open
    }

    fn publish(
        dim: Entity,
        column: ColumnPos,
        subscription: SubscriptionId,
        packet: &'static [u8],
    ) -> MuxerCall {
        MuxerCall::Dim {
            dim,
            columns: DimColumns {
                versions: vec![version(column, subscription, packet)],
                ..DimColumns::default()
            },
        }
    }

    struct TaskMuxer {
        stage: MuxerStage,
        end: InlineEnd<MuxerStage>,
    }

    impl TaskMuxer {
        fn new() -> Self {
            Self {
                stage: MuxerStage::new(CompressionThreshold::default(), Placement::Thread),
                end: InlineEnd::new(),
            }
        }

        fn apply(&mut self, calls: impl IntoIterator<Item = MuxerCall>) -> Vec<MuxerOutput> {
            for call in calls {
                self.stage.receive(call);
            }
            self.end.step(&mut self.stage).collect()
        }

        fn end_packs(&mut self) -> Vec<MuxerOutput> {
            while self.end.wait(&mut self.stage) {}
            self.apply([])
        }
    }

    fn column_packets(outputs: &[MuxerOutput]) -> Vec<&PacketPayload> {
        outputs
            .iter()
            .filter_map(|output| match output {
                MuxerOutput::Packets(packets) => Some(packets),
                _ => None,
            })
            .flatten()
            .map(|packet| &packet.data)
            .filter(|data| {
                matches!(
                    data,
                    PacketPayload::ChunkLoad { .. } | PacketPayload::BlockUpdate(_)
                )
            })
            .collect()
    }

    #[test]
    fn a_block_change_during_a_pack_reaches_the_viewer_once_after_the_column() {
        let dim = EcsWorld::new().spawn_empty().id();
        let column = ColumnPos::new(0, 0);
        for ends_before_the_tick_does in [false, true] {
            let mut muxer = TaskMuxer::new();
            let asked = muxer.apply([look_at(dim, 0), send()]);
            let subscription = wanted_subscription(&asked, column).expect("the viewer wants it");
            let open = closed_pool();

            let mut early = muxer.apply([publish(dim, column, subscription, b"chunk"), send()]);
            early.extend(muxer.apply([block_change(dim, column)]));
            let mut late = Vec::new();
            if ends_before_the_tick_does {
                drop(open);
                early.extend(muxer.end_packs());
                late.extend(muxer.apply([send()]));
            } else {
                early.extend(muxer.apply([send()]));
                drop(open);
                late.extend(muxer.end_packs());
            }
            late.extend(muxer.apply([send()]));

            assert!(column_packets(&early).is_empty());
            assert!(
                matches!(
                    column_packets(&late)[..],
                    [
                        PacketPayload::ChunkLoad { .. },
                        PacketPayload::BlockUpdate(_)
                    ]
                ),
                "{ends_before_the_tick_does}"
            );
        }
    }

    #[test]
    fn a_pack_of_a_dropped_subscription_does_not_answer_the_next_one() {
        let dim = EcsWorld::new().spawn_empty().id();
        let column = ColumnPos::new(0, 0);
        let mut muxer = TaskMuxer::new();
        let asked = muxer.apply([look_at(dim, 0), send()]);
        let old = wanted_subscription(&asked, column).expect("the viewer wants it");
        let open = closed_pool();

        muxer.apply([publish(dim, column, old, b"old"), send()]);
        muxer.apply([look_at(dim, 10), send()]);
        let asked = muxer.apply([look_at(dim, 0), send()]);
        let new = wanted_subscription(&asked, column).expect("the viewer wants it again");
        muxer.apply([publish(dim, column, new, b"new"), send()]);
        drop(open);
        let sent = muxer.end_packs();

        let packed = packed(b"new", CompressionThreshold::default());
        assert!(matches!(
            column_packets(&sent)[..],
            [PacketPayload::ChunkLoad { packet, .. }] if *packet == packed
        ));
    }

    #[test]
    fn a_departure_is_answered_while_a_pack_is_open() {
        let dim = EcsWorld::new().spawn_empty().id();
        let column = ColumnPos::new(0, 0);
        let mut link = test_link(Placement::Thread);
        link.send(look_at(dim, 0));
        link.send(send());
        block_on(link.answered());
        let asked: Vec<_> = link.outputs().collect();
        let subscription = wanted_subscription(&asked, column).expect("the viewer wants it");
        let open = closed_pool();

        link.send(publish(dim, column, subscription, b"chunk"));
        link.send(send());
        link.send(look_at(dim, 10));
        link.send(MuxerCall::Flush);
        block_on(link.answered());

        assert!(link.is_answered());
        let outputs: Vec<_> = link.outputs().collect();
        assert_eq!(output_kinds(&outputs), ["cache_center"]);
        assert_eq!(sent_ticks(&outputs), [1]);
        drop(open);
    }
}
