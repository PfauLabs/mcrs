use std::collections::VecDeque;
use std::fmt;
use std::time::Duration;

use bevy::ecs::prelude::{Insert, On, Query, Res, ResMut, Resource};
use bevy::log::{error, warn};
use bevy::math::IVec3;
use bevy::tasks::{AsyncComputeTaskPool, Task};
use mcrs_minecraft_biome_file::BiomeFile;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_entity::SignUpdate;
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_chunk::section::Biomes;
use mcrs_minecraft_chunk::{PalettedContainer, SectionKind};
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_network::Instant;
use mcrs_minecraft_protocol::{Decode, Error};
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundBlockChangedAck, ClientboundBlockEntityData, ClientboundBlockUpdate,
    ClientboundChunkBatchFinished, ClientboundChunkBatchStart, ClientboundChunksBiomes,
    ClientboundForgetLevelChunk, ClientboundLevelChunkWithLight, ClientboundLightUpdate,
    ClientboundSectionBlocksUpdate,
};
use mcrs_minecraft_protocol_clientbound::light_codec::{ColumnLight, unpack_light_data};
use mcrs_minecraft_registries::{CurrentRegistries, Registries};
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, SectionPos};

use crate::column_store::KeptSquare;
use mcrs_minecraft_client_column::{AIR, Column, ColumnDecodeError, Dimension};
use mcrs_minecraft_client_session::{ChunkCacheCenter, ChunkCacheRadius, CurrentDimension};
use mcrs_minecraft_volume::ColumnLayout;

#[derive(Resource)]
pub struct Arrivals {
    queue: VecDeque<Arrival>,
    batch_started_at: Option<Instant>,
    nanos_per_column: f64,
    old_samples_weight: u32,
}

impl Default for Arrivals {
    fn default() -> Self {
        Self {
            queue: VecDeque::new(),
            batch_started_at: None,
            nanos_per_column: START_NANOS_PER_COLUMN,
            old_samples_weight: 1,
        }
    }
}

#[derive(Debug)]
pub(crate) enum RefusedChunk {
    Packet(Error),
    TrailingBytes(usize),
    Column {
        pos: ColumnPos,
        error: ColumnDecodeError,
    },
}

impl fmt::Display for RefusedChunk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RefusedChunk::Packet(error) => write!(f, "chunk packet: {error:?}"),
            RefusedChunk::TrailingBytes(left) => write!(f, "chunk packet: {left} bytes left over"),
            RefusedChunk::Column { pos, error } => write!(f, "column {pos:?}: {error}"),
        }
    }
}

pub(crate) enum Arrival {
    Enter(Dimension),
    Column(Task<Result<Option<(ColumnPos, Column)>, RefusedChunk>>),
    Light(ColumnPos, ColumnLight),
    Biomes(Result<Vec<ColumnBiomes>, RefusedChunk>),
    Blocks(Vec<BlockChange>),
    Sign(BlockPos, SignUpdate),
    Acknowledge(i32),
    Forget(ColumnPos),
    View(KeptSquare),
    BatchEnd {
        size: u32,
        elapsed: Option<Duration>,
    },
}

pub(crate) struct ColumnBiomes {
    pub(crate) pos: ColumnPos,
    pub(crate) sections: Vec<PalettedContainer<u8, { Biomes::SIZE }>>,
}

pub(crate) struct BlockChange {
    pub(crate) pos: BlockPos,
    pub(crate) state: BlockStateId,
}

const START_NANOS_PER_COLUMN: f64 = 2_000_000.0;
const MAX_OLD_SAMPLES_WEIGHT: u32 = 49;
const CLAMP_COEFFICIENT: f64 = 3.0;

const NANOS_PER_TICK_ON_COLUMNS: f64 = 35_000_000.0;

impl Arrivals {
    pub fn pending(&self) -> usize {
        self.queue.len()
    }

    pub(crate) fn clear(&mut self) {
        self.queue.clear();
        self.batch_started_at = None;
    }

    pub(crate) fn holds_nothing(&self) -> bool {
        self.queue.is_empty() && self.batch_started_at.is_none()
    }

    pub(crate) fn push(&mut self, arrival: Arrival) {
        self.queue.push_back(arrival);
    }

    pub(crate) fn pop(&mut self) -> Option<Arrival> {
        self.queue.pop_front()
    }

    pub(crate) fn put_back(&mut self, arrival: Arrival) {
        self.queue.push_front(arrival);
    }

    pub(crate) fn drop_pending(&mut self) {
        self.queue.clear();
    }

    #[cfg(test)]
    pub(crate) fn columns_decoding(&self) -> bool {
        self.queue
            .iter()
            .any(|arrival| matches!(arrival, Arrival::Column(task) if !task.is_finished()))
    }

    pub(crate) fn rate_after_batch(&mut self, batch_size: u32, elapsed: Option<Duration>) -> f32 {
        if let (Some(elapsed), true) = (elapsed, batch_size > 0) {
            let measured = elapsed.as_nanos() as f64 / f64::from(batch_size);
            let clamped = measured.clamp(
                self.nanos_per_column / CLAMP_COEFFICIENT,
                self.nanos_per_column * CLAMP_COEFFICIENT,
            );
            let weight = f64::from(self.old_samples_weight);
            self.nanos_per_column = (self.nanos_per_column * weight + clamped) / (weight + 1.0);
            self.old_samples_weight = (self.old_samples_weight + 1).min(MAX_OLD_SAMPLES_WEIGHT);
        }
        (NANOS_PER_TICK_ON_COLUMNS / self.nanos_per_column) as f32
    }
}

fn biome_count_of(registries: Option<&CurrentRegistries>) -> Option<usize> {
    registries?
        .registry::<BiomeFile>()
        .map(mcrs_minecraft_registries::Registry::len)
}

fn dimension_type_of<'a>(
    registries: &'a Registries,
    current: &CurrentDimension,
) -> Option<&'a DimensionTypeFile> {
    let dimension_types = registries.registry::<DimensionTypeFile>()?;
    dimension_types.get(Id::checked(
        current.dimension_type.number(),
        dimension_types.len(),
    )?)
}

fn extent_of(dimension_type: &DimensionTypeFile) -> Option<ColumnLayout> {
    ColumnLayout::new(
        dimension_type.min_y >> SectionPos::BITS,
        dimension_type.height >> SectionPos::BITS,
    )
}

fn dimension_of(registries: &Registries, current: &CurrentDimension) -> Option<Dimension> {
    let dimension_type = dimension_type_of(registries, current)?;
    Some(Dimension {
        name: current.key.to_string(),
        extent: extent_of(dimension_type)?,
        sky_light: dimension_type.has_skylight,
    })
}

fn current_extent(
    registries: Option<&CurrentRegistries>,
    current: &Query<&CurrentDimension>,
) -> Option<ColumnLayout> {
    let current = current.single().ok()?;
    extent_of(dimension_type_of(registries?, current)?)
}

pub(crate) fn on_enter_dimension(
    event: On<Insert<CurrentDimension>>,
    current: Query<&CurrentDimension>,
    registries: Option<Res<CurrentRegistries>>,
    mut arrivals: ResMut<Arrivals>,
) {
    let (Ok(current), Some(registries)) = (current.get(event.entity), registries.as_deref()) else {
        return;
    };
    if let Some(dimension) = dimension_of(registries, current) {
        arrivals.push(Arrival::Enter(dimension));
    } else {
        error!(
            "dimension type {} has no extent: columns have nowhere to sit",
            current.dimension_type.number()
        );
    }
}

pub(crate) fn on_level_chunk(
    event: On<Received<ClientboundLevelChunkWithLight<'static>>>,
    blocks: Res<Blocks>,
    registries: Option<Res<CurrentRegistries>>,
    current: Query<&CurrentDimension>,
    mut arrivals: ResMut<Arrivals>,
) {
    let extent = current_extent(registries.as_deref(), &current);
    let biome_count = biome_count_of(registries.as_deref());
    let data = event.data().clone();
    let block_state_count = blocks.state_count();
    let task = AsyncComputeTaskPool::get().spawn(async move {
        let mut bytes = &data[..];
        let packet =
            ClientboundLevelChunkWithLight::decode(&mut bytes).map_err(RefusedChunk::Packet)?;
        if !bytes.is_empty() {
            return Err(RefusedChunk::TrailingBytes(bytes.len()));
        }
        let Some(extent) = extent else {
            return Ok(None);
        };
        let Some(biome_count) = biome_count else {
            error!("a column arrived before the server's biome registry was built");
            return Ok(None);
        };
        let column = Column::decode(
            &packet.chunk_data,
            packet.light_data,
            extent,
            block_state_count,
            biome_count,
        )
        .map_err(|error| RefusedChunk::Column {
            pos: packet.pos,
            error,
        })?;
        let column = column.with_chunk_signs(packet.pos, &packet.chunk_data.block_entities);
        Ok(Some((packet.pos, column)))
    });
    arrivals.push(Arrival::Column(task));
}

fn decode_biomes(
    mut bytes: &[u8],
    extent: ColumnLayout,
    biome_count: usize,
) -> Result<Vec<ColumnBiomes>, RefusedChunk> {
    let packet = ClientboundChunksBiomes::decode(&mut bytes).map_err(RefusedChunk::Packet)?;
    if !bytes.is_empty() {
        return Err(RefusedChunk::TrailingBytes(bytes.len()));
    }
    packet
        .columns
        .iter()
        .map(|column| {
            let pos = ColumnPos::new(column.x, column.z);
            let sections = Column::decode_biomes(column, extent, biome_count)
                .map_err(|error| RefusedChunk::Column { pos, error })?;
            Ok(ColumnBiomes { pos, sections })
        })
        .collect()
}

pub(crate) fn on_chunks_biomes(
    event: On<Received<ClientboundChunksBiomes<'static>>>,
    registries: Option<Res<CurrentRegistries>>,
    current: Query<&CurrentDimension>,
    mut arrivals: ResMut<Arrivals>,
) {
    let (Some(extent), Some(biome_count)) = (
        current_extent(registries.as_deref(), &current),
        biome_count_of(registries.as_deref()),
    ) else {
        return;
    };
    arrivals.push(Arrival::Biomes(decode_biomes(
        event.data(),
        extent,
        biome_count,
    )));
}

pub(crate) fn on_light_update(
    event: On<Received<ClientboundLightUpdate<'static>>>,
    registries: Option<Res<CurrentRegistries>>,
    current: Query<&CurrentDimension>,
    mut arrivals: ResMut<Arrivals>,
) {
    let (Some(update), Some(extent)) = (
        event.packet(),
        current_extent(registries.as_deref(), &current),
    ) else {
        return;
    };
    let pos = ColumnPos::new(update.x.0, update.z.0);
    match unpack_light_data(
        update.light_data,
        (extent.sections().get() as usize).saturating_add(2),
    ) {
        Ok(light) => arrivals.push(Arrival::Light(pos, light)),
        Err(error) => error!("light update for column {pos:?}: {error:#}"),
    }
}

pub(crate) fn on_block_update(
    event: On<Received<ClientboundBlockUpdate>>,
    blocks: Res<Blocks>,
    mut arrivals: ResMut<Arrivals>,
) {
    if let Some(update) = event.packet() {
        let change = BlockChange {
            pos: update.block_pos,
            state: sent_state(update.block_state_id.0, &blocks),
        };
        arrivals.push(Arrival::Blocks(vec![change]));
    }
}

pub(crate) fn on_block_entity_data(
    event: On<Received<ClientboundBlockEntityData>>,
    mut arrivals: ResMut<Arrivals>,
) {
    let Some(update) = event.packet() else {
        return;
    };
    let Some((kind, data)) = &update.data else {
        warn!(
            "block entity update at {:?} that this client cannot read",
            update.pos
        );
        return;
    };
    if !matches!(kind, BlockEntityType::Sign | BlockEntityType::HangingSign) {
        return;
    }
    match SignUpdate::from_compound(data) {
        Ok(texts) => arrivals.push(Arrival::Sign(update.pos, texts)),
        Err(error) => error!("sign update at {:?}: {error}", update.pos),
    }
}

pub(crate) fn on_section_blocks_update(
    event: On<Received<ClientboundSectionBlocksUpdate<'static>>>,
    blocks: Res<Blocks>,
    mut arrivals: ResMut<Arrivals>,
) {
    let Some(update) = event.packet() else {
        return;
    };
    let origin = update.chunk_pos.0 * SectionPos::SIZE as i32;
    let changes = update
        .blocks
        .iter()
        .map(|entry| BlockChange {
            pos: BlockPos::from(
                origin
                    + IVec3::new(
                        i32::from(entry.off_x()),
                        i32::from(entry.off_y()),
                        i32::from(entry.off_z()),
                    ),
            ),
            state: sent_state(entry.block_state(), &blocks),
        })
        .collect();
    arrivals.push(Arrival::Blocks(changes));
}

pub(crate) fn on_block_changed_ack(
    event: On<Received<ClientboundBlockChangedAck>>,
    mut arrivals: ResMut<Arrivals>,
) {
    if let Some(ack) = event.packet() {
        arrivals.push(Arrival::Acknowledge(ack.sequence.0));
    }
}

fn sent_state(number: u16, blocks: &Blocks) -> BlockStateId {
    BlockStateId::checked(number, blocks.state_count()).unwrap_or(AIR)
}

pub(crate) fn on_forget(
    event: On<Received<ClientboundForgetLevelChunk>>,
    mut arrivals: ResMut<Arrivals>,
) {
    if let Some(forget) = event.packet() {
        arrivals.push(Arrival::Forget(ColumnPos::new(forget.x, forget.z)));
    }
}

pub(crate) fn on_view_change(
    event: On<Insert<(ChunkCacheCenter, ChunkCacheRadius)>>,
    views: Query<(&ChunkCacheCenter, &ChunkCacheRadius)>,
    mut arrivals: ResMut<Arrivals>,
) {
    if let Ok((center, radius)) = views.get(event.entity) {
        arrivals.push(Arrival::View(KeptSquare::new(center.0, radius.0)));
    }
}

pub(crate) fn on_batch_start(
    _: On<Received<ClientboundChunkBatchStart>>,
    mut arrivals: ResMut<Arrivals>,
) {
    use bevy::ecs::change_detection::DetectChangesMut;

    arrivals.bypass_change_detection().batch_started_at = Some(Instant::now());
}

pub(crate) fn on_batch_finished(
    event: On<Received<ClientboundChunkBatchFinished>>,
    mut arrivals: ResMut<Arrivals>,
) {
    if let Some(finished) = event.packet() {
        let elapsed = arrivals
            .batch_started_at
            .take()
            .map(|started| started.elapsed());
        arrivals.push(Arrival::BatchEnd {
            size: finished.batch_size.0.max(0) as u32,
            elapsed,
        });
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf};

    use super::*;
    use crate::column_fixtures::{EXTENT, air_column_section, drained, observed};
    use crate::column_store::ColumnStore;
    use mcrs_minecraft_client_column::Columns;

    #[test]
    fn clearing_departs_every_column_and_drops_what_was_on_its_way() {
        let column = || {
            Column::unlit(
                EXTENT.min_section_y(),
                vec![air_column_section(0); EXTENT.sections().get() as usize],
            )
        };
        let (a, b) = (ColumnPos::new(0, 0), ColumnPos::new(1, 0));
        let mut store = ColumnStore::default();
        store.enter(EXTENT);
        store.insert(a, column());
        store.insert(b, column());
        drained(&mut store);

        store.clear();
        let mut departed: Vec<_> = drained(&mut store).iter().map(observed).collect();
        departed.sort_by_key(|(_, pos, _)| *pos);
        assert_eq!(
            departed,
            vec![("departed", a, Vec::new()), ("departed", b, Vec::new())]
        );
        assert!(store.is_empty());
        assert!(store.extent().is_none());
        assert!(store.holds_nothing());

        let mut arrivals = Arrivals {
            batch_started_at: Some(Instant::now()),
            ..Arrivals::default()
        };
        arrivals.push(Arrival::Forget(a));
        assert!(!arrivals.holds_nothing());
        arrivals.clear();
        assert_eq!(arrivals.pending(), 0);
        assert!(arrivals.holds_nothing());
    }

    #[test]
    fn the_vertical_extent_comes_from_the_dimension_type_the_login_named() {
        use mcrs_minecraft_dimension_key::dimension_keys::{OVERWORLD, THE_NETHER};
        use mcrs_minecraft_dimension_key::registry_keys::Dimension;
        let registries = mcrs_minecraft_registry_fixtures::test_registries();
        let types = registries.registry::<DimensionTypeFile>().unwrap();
        let named = |key: &str, dimension: ResourceKeyBuf<Dimension>| {
            let id = types
                .by_name(&ResourceLocationBuf::read(key).unwrap())
                .unwrap();
            CurrentDimension {
                key: dimension,
                dimension_type: Id::checked(id.number(), types.len()).unwrap(),
                is_flat: false,
            }
        };

        let overworld = named("minecraft:overworld", OVERWORLD.into());
        let reach = |current| {
            dimension_of(registries, current)
                .map(|dimension| (dimension.extent, dimension.sky_light))
        };
        assert_eq!(
            reach(&overworld),
            Some((ColumnLayout::new(-4, 24).expect("a column extent"), true))
        );
        let nether = named("minecraft:the_nether", THE_NETHER.into());
        assert_eq!(
            reach(&nether),
            Some((ColumnLayout::new(0, 16).expect("a column extent"), false))
        );
        let past = CurrentDimension {
            key: OVERWORLD.into(),
            dimension_type: Id::checked(types.len() as u16, types.len() + 1).unwrap(),
            is_flat: false,
        };
        assert_eq!(reach(&past), None, "no such dimension type");
    }
}
