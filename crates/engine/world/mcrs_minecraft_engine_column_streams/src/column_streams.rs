use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::lifecycle::Discard;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{
    Added, Changed, Component, Has, Local, On, Or, Populated, Query, Resource, Single, on_message,
};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemCondition};
use bevy_ecs::system::{Res, ResMut};
use bevy_tasks::{ComputeTaskPool, ParallelSliceMut};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_chunk::{BlockLight, SkyLight};
use mcrs_minecraft_engine_column_lifecycle as column_trace;
use mcrs_minecraft_engine_column_lifecycle::{
    ColumnAwaitsLight, ColumnCoverage, ColumnLightGate, ColumnLightSettled, ColumnLoading,
    ColumnStage, ColumnTicket, ColumnTraceLog, LightGated, SectionRelit,
};
use mcrs_minecraft_engine_dimension::{DimensionTypeConfig, HasSkyLight, InDimension};
use mcrs_minecraft_engine_section::{
    ChunkSpawnSet, ColumnIndex, ColumnSections, SectionStageChanged,
};
use mcrs_minecraft_engine_session::{
    ChunkTrackingView, Owner, PlayerViewDistance, SentChunkView, VIEW_MARGIN,
};
use mcrs_minecraft_engine_tick::GameTickSystems;
use mcrs_minecraft_item_registries::registry_names::ListedNames;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_numeric::Divisor;
use mcrs_minecraft_protocol::bytes::Bytes;
use mcrs_minecraft_protocol_clientbound::chunk::LightData;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundLightUpdate;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_wire::VarInt;
use mcrs_voxel::{ColumnPos, SectionPos};
use rustc_hash::FxHashMap;
use std::num::NonZeroUsize;
use tracing::warn;

use crate::column_packet::{
    ColumnWire, SECTION_DATA_BYTES, StoredLight, UnlitColumn, encode_stored_column,
    section_direct_bits,
};
use crate::held_light::{HeldLight, RelitSections};
use crate::landed_columns::LandedColumns;
use crate::light_codec::{build_delta_light_data, build_stored_light_data};
use mcrs_minecraft_anvil::StoredColumn;
use mcrs_minecraft_engine_bus::{
    ColumnAudience, ColumnChange, ColumnRequest, ColumnVersion, PacketPayload, PlayerView,
    SubscriptionId, ViewerPosition,
};
use mcrs_minecraft_engine_columns::{
    ClientColumns, ColumnProduction, ColumnProductionSet, ColumnStoreLink, ColumnStreamSet,
    ColumnUnproduced, Delivery, HeldColumns, ViewedColumn,
};

pub struct ColumnStreamPlugin;

impl Plugin for ColumnStreamPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            (
                (
                    take_column_requests.run_if(column_requests_pending),
                    report_player_views.before(ColumnProductionSet),
                    land_viewed_columns
                        .run_if(columns_viewed)
                        .after(ColumnProductionSet),
                    take_unproduced_columns.run_if(on_message::<ColumnUnproduced>),
                    requeue_covered_columns.run_if(on_message::<ColumnCoverage>),
                    raise_wanted_columns.run_if(columns_queued),
                )
                    .chain()
                    .before(ChunkSpawnSet),
                project_ready_columns
                    .run_if(
                        on_message::<SectionStageChanged>
                            .or_eager(on_message::<SectionRelit>)
                            .or_eager(columns_awaited),
                    )
                    .after(raise_wanted_columns)
                    .before(ColumnLightGate),
                (
                    take_lit_columns.run_if(on_message::<ColumnLightSettled>),
                    publish_ready_columns
                        .run_if(columns_ready)
                        .in_set(GameTickSystems),
                )
                    .chain()
                    .after(ColumnLightGate),
            )
                .in_set(ColumnStreamSet),
        );
        app.register_required_components::<ColumnLoading, ColumnStreams>();
        app.register_required_components::<ColumnSections, RelitSections>();
        app.add_message::<ColumnTicket>();
        app.add_message::<ColumnCoverage>();
        app.add_message::<ColumnUnproduced>();
        app.init_resource::<ColumnRequests>();
        app.add_message::<ColumnAwaitsLight>();
        app.add_message::<ColumnLightSettled>();
        app.add_message::<SectionRelit>();
        app.add_message::<PlayerView>();
        app.add_message::<ViewerPosition>();
        app.add_message::<ColumnVersion>();
        app.add_message::<ColumnChange>();
        app.add_observer(close_player_view);
    }
}

#[derive(Resource, Default)]
pub struct ColumnRequests(pub Vec<ColumnRequest>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pending {
    Queued,
    Fetching,
    Awaiting,
    Lighting,
    Ready,
    Unavailable,
}

#[derive(Component, Default)]
pub struct ColumnStreams {
    subscribed: FxHashMap<ColumnPos, SubscriptionId>,
    pending: FxHashMap<ColumnPos, Pending>,
    held: FxHashMap<ColumnPos, HeldLight>,
    awaited: Vec<ColumnPos>,
    queued: Vec<ColumnPos>,
    ready: Vec<ColumnPos>,
}

impl ColumnStreams {
    #[cfg(feature = "world-access")]
    pub fn subscribed_to(columns: impl IntoIterator<Item = ColumnPos>) -> Self {
        Self {
            subscribed: columns
                .into_iter()
                .map(|column| (column, SubscriptionId::default()))
                .collect(),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn is_subscribed(&self, column: ColumnPos) -> bool {
        self.subscribed.contains_key(&column)
    }

    fn state(&self, column: ColumnPos) -> Option<Pending> {
        self.pending.get(&column).copied()
    }

    fn take_in_state(
        pending: &FxHashMap<ColumnPos, Pending>,
        queue: &mut Vec<ColumnPos>,
        state: Pending,
        columns: &mut Vec<ColumnPos>,
    ) {
        columns.append(queue);
        columns.sort_unstable();
        columns.dedup();
        columns.retain(|column| pending.get(column) == Some(&state));
    }

    fn take_queued(&mut self, columns: &mut Vec<ColumnPos>) {
        Self::take_in_state(&self.pending, &mut self.queued, Pending::Queued, columns);
    }

    fn take_ready(&mut self, columns: &mut Vec<ColumnPos>) {
        Self::take_in_state(&self.pending, &mut self.ready, Pending::Ready, columns);
    }

    fn set(&mut self, column: ColumnPos, next: Pending) {
        self.pending.insert(column, next);
        match next {
            Pending::Queued => self.queued.push(column),
            Pending::Ready => self.ready.push(column),
            Pending::Fetching | Pending::Awaiting | Pending::Lighting | Pending::Unavailable => {}
        }
    }

    fn forget(&mut self, column: ColumnPos) {
        self.subscribed.remove(&column);
        self.pending.remove(&column);
        self.held.remove(&column);
    }

    fn send(
        &mut self,
        column: ColumnPos,
        stored: StoredColumn,
        light: StoredLight,
        changes: &mut MessageWriter<ColumnChange>,
    ) -> Option<ReadyColumn> {
        let subscription = self.subscribed.get(&column).copied()?;
        self.pending.remove(&column);
        if light.unlit == UnlitColumn::Dark {
            let next = HeldLight::of(&stored);
            let holders_miss_light = self.held.get(&column).is_some_and(|held| *held != next);
            self.held.insert(column, next);
            if holders_miss_light {
                changes.write(light_change(
                    column,
                    build_stored_light_data(&stored, light.has_sky_light),
                    ColumnAudience::Holders {
                        except: None,
                        near: None,
                    },
                ));
            }
        }
        Some(ReadyColumn {
            column,
            subscription,
            stored,
            packet: None,
        })
    }
}

impl HeldColumns for ColumnStreams {
    fn holds(&self, column: ColumnPos) -> bool {
        self.is_subscribed(column) && !self.pending.contains_key(&column)
    }
}

fn column_requests_pending(requests: Res<ColumnRequests>) -> bool {
    !requests.0.is_empty()
}

fn columns_queued(dims: Query<&ColumnStreams>) -> bool {
    dims.iter().any(|streams| !streams.queued.is_empty())
}

fn columns_ready(dims: Query<&ColumnStreams>) -> bool {
    dims.iter().any(|streams| !streams.ready.is_empty())
}

fn columns_awaited(dims: Query<&ColumnStreams>) -> bool {
    dims.iter().any(|streams| !streams.awaited.is_empty())
}

fn take_column_requests(
    mut requests: ResMut<ColumnRequests>,
    streams: Option<Single<&mut ColumnStreams>>,
) {
    let Some(mut streams) = streams else {
        requests.0.clear();
        return;
    };
    for request in requests.0.drain(..) {
        match request {
            ColumnRequest::Want {
                column,
                subscription,
            } => {
                streams.subscribed.insert(column, subscription);
                if streams.state(column).is_none() {
                    streams.set(column, Pending::Queued);
                }
            }
            ColumnRequest::Drop(column) => streams.forget(column),
        }
    }
}

pub(crate) fn report_player_views(
    mut players: Populated<
        (
            &mut SentChunkView,
            &Transform,
            &PlayerViewDistance,
            &InDimension,
            &Owner,
        ),
        Or<(
            Changed<Transform>,
            Changed<PlayerViewDistance>,
            Added<SentChunkView>,
        )>,
    >,
    dims: Query<&DimensionTypeConfig>,
    mut views: MessageWriter<PlayerView>,
    mut positions: MessageWriter<ViewerPosition>,
) {
    for (sent_view, transform, distance, in_dim, owner) in &mut players {
        positions.write(ViewerPosition {
            session: owner.0,
            position: transform.translation,
        });
        let Ok(type_config) = dims.get(in_dim.0) else {
            continue;
        };
        let view = ChunkTrackingView::new(
            ColumnPos::from(SectionPos::from(transform.translation)),
            distance.distance().saturating_add(VIEW_MARGIN),
            type_config.section_count,
        );
        if !sent_view
            .map_unchanged(|sent| &mut sent.0)
            .set_if_neq(Some(view))
        {
            continue;
        }
        views.write(PlayerView {
            session: owner.0,
            view: Some(view),
        });
    }
}

fn close_player_view(
    discard: On<Discard<SentChunkView>>,
    owners: Query<&Owner>,
    mut views: MessageWriter<PlayerView>,
) {
    if let Ok(owner) = owners.get(discard.event().entity) {
        views.write(PlayerView {
            session: owner.0,
            view: None,
        });
    }
}

fn stored_light(light_gated: bool, has_sky_light: bool) -> StoredLight {
    StoredLight {
        has_sky_light,
        unlit: if light_gated {
            UnlitColumn::Dark
        } else {
            UnlitColumn::Fullbright
        },
    }
}

fn light_change(
    column: ColumnPos,
    light_data: LightData<'static>,
    audience: ColumnAudience,
) -> ColumnChange {
    ColumnChange {
        column,
        payload: PacketPayload::LightUpdate(Box::new(ClientboundLightUpdate {
            x: VarInt(column.x),
            z: VarInt(column.z),
            light_data,
        })),
        audience,
    }
}

fn columns_viewed(store: Res<ColumnStoreLink>) -> bool {
    store.has_viewed()
}

pub(crate) fn land_viewed_columns(
    mut store: ResMut<ColumnStoreLink>,
    dims: Single<(&mut ColumnStreams, &ColumnLoading, Has<HasSkyLight>)>,
    light_gated: Option<Res<LightGated>>,
    blocks: Res<Blocks>,
    registries: Res<CurrentRegistries>,
    mut versions: MessageWriter<ColumnVersion>,
    mut changes: MessageWriter<ColumnChange>,
    mut taken: Local<Vec<ReadyColumn>>,
    listed: ListedNames,
) {
    let direct_bits = section_direct_bits(&blocks, &registries);
    let (mut streams, loading, has_sky_light) = dims.into_inner();
    let light = stored_light(light_gated.is_some(), has_sky_light);
    for ViewedColumn {
        column,
        stored,
        delivery,
    } in store.take_viewed()
    {
        match delivery {
            Delivery::Light => {
                if light_gated.is_none() || !streams.holds(column) || loading.lights(column) {
                    continue;
                }
                let next = HeldLight::of(&stored);
                if streams.held.get(&column) == Some(&next) {
                    continue;
                }
                streams.held.insert(column, next);
                let light_data = build_stored_light_data(&stored, has_sky_light);
                changes.write(light_change(column, light_data, ColumnAudience::Everyone));
            }
            Delivery::Version => {
                if streams.state(column) != Some(Pending::Fetching) {
                    continue;
                }
                if loading.lights(column) {
                    streams.set(column, Pending::Queued);
                    continue;
                }
                taken.extend(streams.send(column, stored, light, &mut changes));
            }
        }
    }
    encode_ready(
        &mut taken,
        ColumnWire {
            direct_bits,
            blocks: &blocks,
            light,
            names: listed.get().as_ref(),
        },
        &mut streams,
        &mut versions,
    );
}

fn take_unproduced_columns(
    mut unproduced: MessageReader<ColumnUnproduced>,
    dims: Option<Single<(&mut ColumnStreams, &ColumnLoading)>>,
    store: Res<ColumnStoreLink>,
) {
    let Some(dims) = dims else {
        unproduced.clear();
        return;
    };
    let (mut streams, loading) = dims.into_inner();
    for &ColumnUnproduced(column) in unproduced.read() {
        if streams.state(column) != Some(Pending::Fetching) {
            continue;
        }
        let next = if loading.is_column_loaded(column) && !store.is_refused(column) {
            Pending::Queued
        } else {
            Pending::Unavailable
        };
        streams.set(column, next);
    }
}

fn requeue_covered_columns(
    mut coverage: MessageReader<ColumnCoverage>,
    streams: Option<Single<&mut ColumnStreams>>,
) {
    let Some(mut streams) = streams else {
        coverage.clear();
        return;
    };
    for &change in coverage.read() {
        let (column, waiting) = match change {
            ColumnCoverage::Entered(column) => (column, [Pending::Unavailable; 2]),
            ColumnCoverage::Unlit(column) => (column, [Pending::Awaiting, Pending::Lighting]),
            ColumnCoverage::Left(_) => continue,
        };
        if streams
            .state(column)
            .is_some_and(|state| waiting.contains(&state))
        {
            streams.set(column, Pending::Queued);
        }
    }
}

fn raise_wanted_columns(
    mut dims: Query<(&mut ColumnStreams, &ColumnLoading)>,
    store: Res<ColumnStoreLink>,
    mut production: ResMut<ColumnProduction>,
    mut queued: Local<Vec<ColumnPos>>,
) {
    for (mut streams, loading) in &mut dims {
        streams.take_queued(&mut queued);
        for column in queued.drain(..) {
            if loading.lights(column) {
                streams.set(column, Pending::Awaiting);
                streams.awaited.push(column);
            } else if production.want(column, &store) {
                streams.set(column, Pending::Fetching);
            } else {
                streams.set(column, Pending::Queued);
            }
        }
    }
}

fn project_ready_columns(
    dims: Option<Single<(&ColumnIndex, &mut ColumnStreams)>>,
    mut changes: MessageReader<SectionStageChanged>,
    mut relit: MessageReader<SectionRelit>,
    positions: Query<&SectionPos>,
    mut relit_sections: Query<&mut RelitSections>,
    landed: LandedColumns,
    light_gated: Option<Res<LightGated>>,
    mut awaiting_light: MessageWriter<ColumnAwaitsLight>,
    mut candidates: Local<Vec<ColumnPos>>,
    mut relit_held: Local<Vec<ColumnPos>>,
    traces: Option<Res<ColumnTraceLog>>,
) {
    let Some(dims) = dims else {
        return;
    };
    let (column_index, mut streams) = dims.into_inner();
    for change in relit.read() {
        let Ok(pos) = positions.get(change.section) else {
            continue;
        };
        let column = ColumnPos::from(*pos);
        if !streams.holds(column) {
            candidates.push(column);
            continue;
        }
        let Some(slot) = column_index.get(&column) else {
            continue;
        };
        if let Ok(mut sections) = relit_sections.get_mut(slot.entity) {
            sections.note(change);
            relit_held.push(column);
        }
    }
    relit_held.sort_unstable();
    relit_held.dedup();
    awaiting_light.write_batch(relit_held.drain(..).map(ColumnAwaitsLight));
    candidates.append(&mut streams.awaited);
    for change in changes.read().filter(|change| change.landed()) {
        candidates.extend(ColumnPos::from(change.pos).square(1));
    }
    if streams.pending.is_empty() {
        candidates.clear();
        return;
    }
    candidates.sort_unstable();
    candidates.dedup();
    let await_light = light_gated.is_some();
    for column in candidates.drain(..) {
        if streams.state(column) != Some(Pending::Awaiting) || !column_index.0.contains_key(&column)
        {
            continue;
        }
        let ready = column.square(1).all(|near| {
            if await_light && near == column {
                landed.lit(near)
            } else {
                landed.landed(near)
            }
        });
        if !ready {
            continue;
        }
        let next = if await_light {
            awaiting_light.write(ColumnAwaitsLight(column));
            Pending::Lighting
        } else {
            column_trace::mark(traces.as_deref(), column, ColumnStage::Ready);
            Pending::Ready
        };
        streams.set(column, next);
    }
}

fn take_lit_columns(
    mut settled: MessageReader<ColumnLightSettled>,
    dims: Option<
        Single<(
            &ColumnIndex,
            &DimensionTypeConfig,
            Has<HasSkyLight>,
            &mut ColumnStreams,
        )>,
    >,
    mut relit_sections: Query<&mut RelitSections>,
    light: Query<(&SectionPos, &BlockLight, &SkyLight)>,
    mut changes: MessageWriter<ColumnChange>,
    traces: Option<Res<ColumnTraceLog>>,
) {
    let Some(dims) = dims else {
        return;
    };
    let (column_index, rows, has_sky_light, mut streams) = dims.into_inner();
    let min_section_y = rows.min_y >> SectionPos::BITS;
    for &ColumnLightSettled(column) in settled.read() {
        if streams.state(column) == Some(Pending::Lighting) {
            column_trace::mark(traces.as_deref(), column, ColumnStage::Ready);
            streams.set(column, Pending::Ready);
            continue;
        }
        let Some(slot) = column_index.get(&column) else {
            continue;
        };
        let Ok(mut relit) = relit_sections.get_mut(slot.entity) else {
            continue;
        };
        if !streams.holds(column) {
            relit.clear();
            continue;
        }
        let mut unheld = relit.take_unheld(streams.held.get_mut(&column), &light);
        relit.clear();
        if unheld.is_empty() {
            continue;
        }
        let light_data = build_delta_light_data(
            min_section_y,
            has_sky_light,
            &mut unheld.block,
            &mut unheld.sky,
        );
        changes.write(light_change(column, light_data, ColumnAudience::Everyone));
    }
}

pub(crate) struct ReadyColumn {
    column: ColumnPos,
    subscription: SubscriptionId,
    stored: StoredColumn,
    packet: Option<Bytes>,
}

const CHUNKS_PER_THREAD: NonZeroUsize = NonZeroUsize::new(4).unwrap();

fn encode_ready(
    ready: &mut Vec<ReadyColumn>,
    wire: ColumnWire<'_>,
    streams: &mut ColumnStreams,
    versions: &mut MessageWriter<ColumnVersion>,
) {
    let encode_all = |_, ready: &mut [ReadyColumn]| {
        let mut sections = Vec::with_capacity(SECTION_DATA_BYTES);
        for column in ready {
            column.packet =
                encode_stored_column(column.column, &column.stored, wire, &mut sections);
        }
    };
    let pool = ComputeTaskPool::try_get();
    let mut columns = ready.as_mut_slice();
    let parallel = pool
        .and_then(|pool| NonZeroUsize::new(pool.thread_num()).map(|threads| (pool, threads)))
        .filter(|(_, threads)| columns.len() > 1 && threads.get() > 1);
    match parallel {
        Some((pool, threads)) => {
            let per_thread = Divisor::<NonZeroUsize>::new(threads).div_ceil(columns.len());
            let chunk = Divisor::<NonZeroUsize>::new(CHUNKS_PER_THREAD).div_ceil(per_thread);
            columns.par_chunk_map_mut(pool, chunk, encode_all);
        }
        None => encode_all(0, columns),
    }
    for ready in ready.drain(..) {
        match ready.packet {
            Some(packet) => {
                versions.write(ColumnVersion {
                    column: ready.column,
                    subscription: ready.subscription,
                    packet,
                });
            }
            None => streams.set(ready.column, Pending::Unavailable),
        }
    }
}

fn publish_ready_columns(
    mut dims: Query<(&ColumnIndex, &mut ColumnStreams, Has<HasSkyLight>)>,
    snapshots: ClientColumns,
    light_gated: Option<Res<LightGated>>,
    blocks: Res<Blocks>,
    registries: Res<CurrentRegistries>,
    mut versions: MessageWriter<ColumnVersion>,
    mut changes: MessageWriter<ColumnChange>,
    traces: Option<Res<ColumnTraceLog>>,
    mut ready: Local<Vec<ColumnPos>>,
    mut taken: Local<Vec<ReadyColumn>>,
    listed: ListedNames,
) {
    let direct_bits = section_direct_bits(&blocks, &registries);
    for (column_index, mut streams, has_sky_light) in &mut dims {
        let light = stored_light(light_gated.is_some(), has_sky_light);
        streams.take_ready(&mut ready);
        for column in ready.drain(..) {
            let stored = column_index
                .0
                .get(&column)
                .and_then(|slot| snapshots.take(slot.entity));
            let Some(stored) = stored else {
                warn!(
                    col_x = column.x,
                    col_z = column.z,
                    "a ready column lost a section before it went out"
                );
                streams.set(column, Pending::Queued);
                continue;
            };
            column_trace::mark(traces.as_deref(), column, ColumnStage::Sent);
            taken.extend(streams.send(column, stored, light, &mut changes));
        }
        encode_ready(
            &mut taken,
            ColumnWire {
                direct_bits,
                blocks: &blocks,
                light,
                names: listed.get().as_ref(),
            },
            &mut streams,
            &mut versions,
        );
    }
}

#[cfg(test)]
mod tests {
    use bevy_ecs::entity::Entity;
    use bevy_ecs::schedule::Schedule;
    use bevy_ecs::world::Mut;
    use mcrs_engine_store::{ChunkVersion, StoreInput, StoreOutput, VersionedChunk};
    use mcrs_minecraft_anvil::StoredSection;
    use mcrs_minecraft_chunk::voxel_palette::BiomePalette;
    use mcrs_minecraft_chunk::{ChunkBlocks, LightStorage};
    use mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus;
    use mcrs_minecraft_core::MaxViewDistance;
    use mcrs_minecraft_engine_block_update::BlockPlaced;
    use mcrs_minecraft_engine_bus::{GameTime, WallClock};
    use mcrs_minecraft_engine_column_lifecycle::LOADING_RINGS;
    use mcrs_minecraft_engine_columns::{
        ColumnLanding, ColumnStorePlugin, GenerationAnswer, GenerationOutcome,
        PendingColumnHeightmaps, WantKind,
    };
    use mcrs_minecraft_engine_dimension::Dimension;
    use mcrs_minecraft_engine_section::{ColumnSlot, SectionIndex, SectionStates};
    use mcrs_minecraft_heightmap::ColumnHeightmapSet;
    use mcrs_minecraft_volume::ColumnLayout;
    use mcrs_voxel::BlockStateId;

    use super::*;
    use bevy_ecs::message::Messages;
    use mcrs_minecraft_engine_column_lifecycle::TicketPlugin;
    use mcrs_minecraft_engine_session::PlayerSession;
    use mcrs_minecraft_engine_tick::TickSet;

    fn store_app() -> App {
        let mut app = App::new();
        app.add_plugins(ColumnStorePlugin::<ColumnStreams>::default());
        app.add_message::<BlockPlaced>();
        app.add_message::<SectionStageChanged>();
        app.add_message::<ColumnLightSettled>();
        app.init_resource::<PendingColumnHeightmaps>();
        app.insert_resource(WallClock { unix_millis: 0 });
        app
    }

    fn run_tick(app: &mut App) {
        app.world_mut().run_schedule(ColumnLanding);
        app.world_mut().run_schedule(FixedUpdate);
    }

    fn stream_state(app: &App, dim: Entity, column: ColumnPos) -> Option<Pending> {
        let Some(streams) = app.world().get::<ColumnStreams>(dim) else {
            panic!("the dimension keeps its streams");
        };
        streams.state(column)
    }

    #[test]
    fn a_fetching_column_that_nothing_produces_streams_again_when_the_dimension_loads_it() {
        struct Case {
            column: ColumnPos,
            state: Pending,
            wanted: bool,
            why: &'static str,
        }
        let ticket = ColumnPos::new(0, 0);
        let cases = [
            Case {
                column: ColumnPos::new(1, 0),
                state: Pending::Awaiting,
                wanted: false,
                why: "a column in the lit area waits for the dimension",
            },
            Case {
                column: ColumnPos::new(LOADING_RINGS, 0),
                state: Pending::Fetching,
                wanted: true,
                why: "a loaded column outside the lit area comes from the dimension through production",
            },
            Case {
                column: ColumnPos::new(40, 0),
                state: Pending::Unavailable,
                wanted: false,
                why: "a column outside the loaded area stays out of production",
            },
        ];
        for case in cases {
            let mut app = store_app();
            app.add_plugins(TicketPlugin);
            app.init_resource::<mcrs_minecraft_engine_bus::GameTime>();
            let mut streams = ColumnStreams::default();
            streams
                .subscribed
                .insert(case.column, SubscriptionId::default());
            streams.set(case.column, Pending::Fetching);
            let dim = app
                .world_mut()
                .spawn((
                    Dimension,
                    SectionIndex::new(),
                    streams,
                    ColumnLoading::bounded(0..=0),
                ))
                .id();
            app.world_mut()
                .spawn(SentChunkView(Some(ChunkTrackingView::new(ticket, 40, 16))));
            run_tick(&mut app);
            app.world_mut()
                .resource_scope(|world, mut production: Mut<ColumnProduction>| {
                    assert!(production.want(case.column, world.resource::<ColumnStoreLink>()));
                });
            run_tick(&mut app);
            app.world_mut()
                .resource_mut::<ColumnStoreLink>()
                .receive(vec![StoreOutput::Missing { key: case.column }]);
            run_tick(&mut app);
            let unproduced = app.world().resource::<Messages<ColumnUnproduced>>();
            assert!(
                unproduced
                    .get_cursor()
                    .read(unproduced)
                    .any(|&ColumnUnproduced(column)| column == case.column),
                "a store that has no column and does not generate drops it"
            );
            let mut schedule = Schedule::default();
            schedule.add_systems(
                (
                    take_unproduced_columns,
                    requeue_covered_columns,
                    raise_wanted_columns,
                )
                    .chain(),
            );
            schedule.run(app.world_mut());
            assert_eq!(
                stream_state(&app, dim, case.column),
                Some(Pending::Unavailable)
            );
            assert!(app.world().resource::<ColumnProduction>().is_idle());

            app.world_mut().write_message(ColumnTicket::Raise(ticket));
            run_tick(&mut app);
            schedule.run(app.world_mut());

            assert_eq!(
                stream_state(&app, dim, case.column),
                Some(case.state),
                "{}",
                case.why
            );
            assert_eq!(
                !app.world().resource::<ColumnProduction>().is_idle(),
                case.wanted,
                "{}",
                case.why
            );
        }
    }

    fn loading_around(column: ColumnPos) -> ColumnLoading {
        let mut app = App::new();
        app.add_plugins(TicketPlugin);
        let dim = app
            .world_mut()
            .spawn((ColumnLoading::bounded(0..=0), SectionIndex::new()))
            .id();
        app.world_mut().write_message(ColumnTicket::Raise(column));
        app.world_mut().run_schedule(FixedUpdate);
        app.world_mut()
            .entity_mut(dim)
            .take()
            .expect("the dimension keeps its column loading")
    }

    fn spawn_waiting_dimension(app: &mut App, waiting: ColumnPos, column: Entity) -> Entity {
        let mut index = ColumnIndex::default();
        index.insert(waiting, ColumnSlot { entity: column });
        let loading = loading_around(ColumnPos::new(0, 0));
        let mut streams = ColumnStreams::default();
        streams
            .subscribed
            .insert(waiting, SubscriptionId::default());
        streams.set(waiting, Pending::Queued);
        let dim = app
            .world_mut()
            .spawn((
                Dimension,
                SectionIndex::new(),
                index,
                DimensionTypeConfig::new(0, 16),
                loading,
                streams,
            ))
            .id();
        app.world_mut()
            .spawn(SentChunkView(Some(ChunkTrackingView::new(
                ColumnPos::new(LOADING_RINGS, 0),
                4,
                16,
            ))));
        dim
    }

    #[test]
    fn a_ticket_column_that_waits_for_a_failed_neighbour_asks_the_generator_once() {
        let waiting = ColumnPos::new(LOADING_RINGS, 0);
        let outside: Vec<ColumnPos> = (-1..=1)
            .map(|z| ColumnPos::new(LOADING_RINGS + 1, z))
            .collect();
        let mut app = store_app();
        app.insert_resource(LightGated);
        app.world_mut()
            .resource_mut::<ColumnStoreLink>()
            .generate_through_world();
        let column = app
            .world_mut()
            .spawn((
                ColumnSections::new(0, 0),
                ColumnHeightmapSet::new(
                    mcrs_minecraft_volume::ColumnLayout::new(0, 1).expect("a column extent"),
                ),
            ))
            .id();
        let dim = spawn_waiting_dimension(&mut app, waiting, column);
        app.add_systems(
            FixedUpdate,
            (
                take_unproduced_columns.run_if(on_message::<ColumnUnproduced>),
                raise_wanted_columns.run_if(columns_queued),
            )
                .chain()
                .after(TickSet::DomainInput)
                .before(ColumnProductionSet),
        );
        let mut sent = Vec::new();
        let mut asks = Vec::new();
        let mut asked: FxHashMap<ColumnPos, usize> = FxHashMap::default();
        let mut delivered = Vec::new();
        let mut unproduced = 0;
        for _ in 0..12 {
            run_tick(&mut app);
            unproduced += app
                .world_mut()
                .resource_mut::<Messages<ColumnUnproduced>>()
                .drain()
                .filter(|&ColumnUnproduced(column)| column == waiting)
                .count();
            let mut store = app.world_mut().resource_mut::<ColumnStoreLink>();
            let mut answers = Vec::new();
            let mut generated = Vec::new();
            store.take_sent(&mut sent);
            for input in sent.drain(..) {
                if let StoreInput::Get { key } = input
                    && outside.contains(&key)
                {
                    answers.push(StoreOutput::Missing { key });
                }
            }
            store.take_generation_asks(&mut asks);
            for ask in asks.drain(..) {
                if ask.kind == WantKind::IfMissing && outside.contains(&ask.column) {
                    *asked.entry(ask.column).or_default() += 1;
                    generated.push(GenerationAnswer {
                        column: ask.column,
                        outcome: GenerationOutcome::Failed,
                    });
                }
            }
            store.receive(answers);
            store.receive_generated(generated);
        }

        delivered.extend(
            app.world_mut()
                .resource_mut::<ColumnStoreLink>()
                .take_viewed()
                .map(|viewed| viewed.column),
        );
        for column in &outside {
            assert_eq!(
                asked.get(column).copied(),
                Some(1),
                "a failed neighbour of {column:?} is generated once while a ticket holds the waiting column"
            );
        }
        assert_eq!(
            stream_state(&app, dim, waiting),
            Some(Pending::Fetching),
            "the waiting column stays in production rather than unavailable"
        );
        assert_eq!(unproduced, 0, "the waiting column is never dropped");
        assert!(
            !delivered.contains(&waiting),
            "the waiting column stays unsent"
        );
        assert!(
            !app.world().resource::<ColumnProduction>().is_idle(),
            "the production keeps the waiting column"
        );
    }

    fn lit_column(level: u8) -> StoredColumn {
        let mut stored = StoredColumn::new(
            ChunkStatus::Full,
            0,
            ColumnHeightmapSet::new(ColumnLayout::new(0, 1).expect("a column extent")),
        );
        stored.sections.push(StoredSection::new(
            ChunkBlocks::new(SectionStates::homogeneous(BlockStateId::AIR)),
            BiomePalette::default(),
            Some(BlockLight(LightStorage::Uniform(level))),
            None,
        ));
        stored
    }

    fn stream_app() -> (App, Entity) {
        let mut app = store_app();
        app.add_plugins((TicketPlugin, ColumnStreamPlugin));
        app.init_resource::<GameTime>();
        app.insert_resource(mcrs_minecraft_registry_fixtures::blocks().clone());
        app.insert_resource(CurrentRegistries::new(
            mcrs_minecraft_registry_fixtures::test_registries().clone(),
        ));
        let dim = app
            .world_mut()
            .spawn((
                Dimension,
                SectionIndex::new(),
                ColumnIndex::default(),
                DimensionTypeConfig::new(0, 16),
                ColumnLoading::bounded(0..=0),
            ))
            .id();
        (app, dim)
    }

    fn lit_stream_app() -> App {
        let (mut app, _) = stream_app();
        app.world_mut()
            .resource_mut::<ColumnStoreLink>()
            .generate_through_world();
        app.insert_resource(LightGated);
        app
    }

    fn want_column(app: &mut App, column: ColumnPos) {
        app.world_mut()
            .resource_mut::<ColumnRequests>()
            .0
            .push(ColumnRequest::Want {
                column,
                subscription: SubscriptionId::default(),
            });
    }

    fn versions_sent(app: &mut App, column: ColumnPos, version: u64, level: u8) -> usize {
        let mut sent = Vec::new();
        for _ in 0..4 {
            run_tick(app);
            let mut store = app.world_mut().resource_mut::<ColumnStoreLink>();
            store.take_sent(&mut sent);
            let answers = sent
                .drain(..)
                .filter_map(|input| match input {
                    StoreInput::Get { key } if key == column => Some(StoreOutput::Found {
                        key,
                        chunk: VersionedChunk {
                            version: ChunkVersion(version),
                            chunk: lit_column(level),
                        },
                    }),
                    _ => None,
                })
                .collect();
            store.receive(answers);
        }
        app.world_mut()
            .resource_mut::<Messages<ColumnVersion>>()
            .drain()
            .count()
    }

    #[test]
    fn a_holder_gets_the_light_that_changed_before_the_version_of_a_later_viewer() {
        let column = ColumnPos::new(40, 0);
        let mut app = lit_stream_app();
        app.world_mut()
            .spawn(SentChunkView(Some(ChunkTrackingView::new(column, 2, 16))));

        let mut updates = Vec::new();
        for (version, level) in [(1, 3), (2, 9)] {
            want_column(&mut app, column);
            let versions = versions_sent(&mut app, column, version, level);
            assert_eq!(versions, 1, "viewer {version} gets the column");
            updates.push(
                app.world_mut()
                    .resource_mut::<Messages<ColumnChange>>()
                    .drain()
                    .filter(|change| matches!(change.payload, PacketPayload::LightUpdate(_)))
                    .count(),
            );
        }
        assert_eq!(updates, [0, 1]);
    }

    #[test]
    fn a_column_asked_for_before_a_view_reaches_it_is_produced_when_a_view_does() {
        let column = ColumnPos::new(40, 0);
        let mut app = lit_stream_app();
        let viewer = app
            .world_mut()
            .spawn(SentChunkView(Some(ChunkTrackingView::new(
                ColumnPos::new(0, 0),
                2,
                16,
            ))))
            .id();
        run_tick(&mut app);

        want_column(&mut app, column);
        assert_eq!(versions_sent(&mut app, column, 1, 3), 0);
        assert!(
            app.world().resource::<ColumnProduction>().is_idle(),
            "a column that no view reaches is no work for production"
        );

        app.world_mut()
            .entity_mut(viewer)
            .insert(SentChunkView(Some(ChunkTrackingView::new(column, 2, 16))));
        assert_eq!(versions_sent(&mut app, column, 1, 3), 1);
    }

    #[test]
    fn a_leave_releases_its_view_in_the_tick_that_reports_the_view_of_a_join() {
        let (mut app, dim) = stream_app();
        let distance = PlayerViewDistance::new(12, MaxViewDistance::default());
        let join = |app: &mut App, session: u32| {
            app.world_mut()
                .spawn((
                    Owner(PlayerSession(session)),
                    SentChunkView::default(),
                    distance,
                    Transform::default(),
                    InDimension(dim),
                ))
                .id()
        };
        let reported = |app: &mut App| -> Vec<PlayerView> {
            app.world_mut()
                .resource_mut::<Messages<PlayerView>>()
                .drain()
                .collect()
        };
        let view = Some(ChunkTrackingView::new(
            ColumnPos::new(0, 0),
            distance.distance() + VIEW_MARGIN,
            1,
        ));
        let view_of = |session, view| PlayerView {
            session: PlayerSession(session),
            view,
        };
        let leaver = join(&mut app, 1);
        run_tick(&mut app);
        assert_eq!(reported(&mut app), [view_of(1, view)]);

        let table = app.world().entity(leaver).archetype().table_id();
        app.world_mut().entity_mut(leaver).remove::<SentChunkView>();
        assert_eq!(app.world().entity(leaver).archetype().table_id(), table);
        join(&mut app, 2);
        run_tick(&mut app);
        app.world_mut().despawn(leaver);

        assert_eq!(reported(&mut app), [view_of(1, None), view_of(2, view)]);
    }
}
