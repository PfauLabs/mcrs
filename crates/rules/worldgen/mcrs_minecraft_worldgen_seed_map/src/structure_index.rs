use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_voxel::{BlockPos, BoundingBox, ColumnPos};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use glam::IVec3;
use mcrs_minecraft_biome::biome_climate::{BiomeClimate, RAIN_TEMPERATURE, temperature};
use mcrs_minecraft_biome::climate::TargetPoint;
use mcrs_minecraft_biome::source::BiomeSource;
use mcrs_minecraft_block_predicate::predicate::HeightmapName;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_noise::sample_grid::SampleGrid;
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_value_provider::HeightContext;
use mcrs_minecraft_worldgen::beard::{Beard, BeardPiece, JunctionPoint};
use mcrs_minecraft_worldgen_aquifer::aquifer_memory::AquiferMemory;
use mcrs_minecraft_worldgen_density::program::Workspace;
use mcrs_minecraft_worldgen_density_function::CLIMATE_ROOTS;
use mcrs_minecraft_worldgen_density_router::NoiseRouter;
use mcrs_minecraft_worldgen_density_router::NoiseTerrain;
use mcrs_minecraft_worldgen_feature::placer::{BiomeMask, WorldStates};
use mcrs_minecraft_worldgen_feature::template::Projection;
use mcrs_minecraft_worldgen_structure::placement::{
    SpreadPlacement, excluded_in_range, fixed_biome_window, frequency_gate, ring_starts,
    scan_biome_window, select_with_removal,
};
use mcrs_minecraft_worldgen_structure::{StructurePlacement, TerrainAdaptation};
use rayon::prelude::*;

use crate::base_height::{base_column, base_height, extent, heightmap_kind};
use crate::end_biomes::EndBiomes;
use crate::height_probe::HeightProbe;
use crate::multi_noise_biomes::{MultiNoiseBiomeTable, climate_target_at};
use crate::probe_lattice::ProbeLattice;
use mcrs_minecraft_biome::DecorationStep;
use mcrs_minecraft_heightmap::HeightmapKinds;
use mcrs_minecraft_heightmap::HeightmapPredicates;
use mcrs_minecraft_worldgen_structure::frozen::{
    DimensionStructureTables, FrozenSet, FrozenStructure, FrozenStructures, SetId, StructureId,
};
use mcrs_minecraft_worldgen_structure::locate::{LocatePlacement, MAX_SEARCH_RADIUS, locate};
use mcrs_minecraft_worldgen_structure::piece::{Junction, Piece, Start};
use mcrs_minecraft_worldgen_structure::piece_nbt::PieceContext;
use mcrs_minecraft_worldgen_structure::plan::{layout, site};
use mcrs_minecraft_worldgen_structure::site::{BaseColumn, Context, Site, SiteWorld};

#[derive(Clone)]
pub enum BiomeLookup {
    MultiNoise(Arc<MultiNoiseBiomeTable>),
    Fixed(u16),
    TheEnd(EndBiomes),
    None,
}

impl BiomeLookup {
    #[must_use]
    pub fn new(
        multi_noise: Option<&Arc<MultiNoiseBiomeTable>>,
        biome: Option<&BiomeSource>,
        end: EndBiomes,
    ) -> Self {
        match (multi_noise, biome) {
            (Some(table), _) => BiomeLookup::MultiNoise(Arc::clone(table)),
            (None, Some(BiomeSource::Fixed { biome })) => BiomeLookup::Fixed(biome.number()),
            (None, Some(BiomeSource::TheEnd)) => BiomeLookup::TheEnd(end),
            (None, _) => BiomeLookup::None,
        }
    }
}

pub const MAX_STRUCTURE_DISTANCE: i32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StartTile {
    pub x: i32,
    pub z: i32,
}

const _: () = assert!(StartTile::SIDE == 2 * MAX_STRUCTURE_DISTANCE);

impl StartTile {
    pub const SIDE: i32 = 16;

    pub fn containing(chunk: ColumnPos) -> StartTile {
        StartTile {
            x: chunk.x.div_euclid(Self::SIDE),
            z: chunk.z.div_euclid(Self::SIDE),
        }
    }

    pub fn reaching(column: ColumnPos) -> [StartTile; 4] {
        let first = Self::containing(ColumnPos::new(
            column.x - MAX_STRUCTURE_DISTANCE,
            column.z - MAX_STRUCTURE_DISTANCE,
        ));
        [
            first,
            StartTile {
                x: first.x + 1,
                ..first
            },
            StartTile {
                z: first.z + 1,
                ..first
            },
            StartTile {
                x: first.x + 1,
                z: first.z + 1,
            },
        ]
    }

    pub fn chunks(self) -> impl Iterator<Item = ColumnPos> {
        let (min_x, min_z) = (self.x * Self::SIDE, self.z * Self::SIDE);
        (min_x..min_x + Self::SIDE)
            .flat_map(move |x| (min_z..min_z + Self::SIDE).map(move |z| ColumnPos::new(x, z)))
    }
}

fn footprint(column: ColumnPos) -> BoundingBox {
    BoundingBox {
        min: BlockPos::new(column.x * 16, i32::MIN, column.z * 16),
        max: BlockPos::new(column.x * 16 + 15, i32::MAX, column.z * 16 + 15),
    }
}

struct GatedChunk {
    chunk: ColumnPos,
    order: usize,
    set: SetId,
}

type JunctionMap = fn(&Junction) -> JunctionPoint;

fn junction_point(junction: &Junction) -> JunctionPoint {
    JunctionPoint {
        x: junction.source_x,
        ground_y: junction.source_ground_y,
        z: junction.source_z,
    }
}

type RingSets = Vec<(SetId, Vec<ColumnPos>)>;

pub struct IndexInputs {
    pub tables: Arc<DimensionStructureTables>,
    pub seed: i64,
    pub terrain: Arc<NoiseTerrain>,
    pub biomes: BiomeLookup,
    pub predicates: HeightmapPredicates,
    pub world: Arc<WorldStates>,
    pub climate: Arc<[BiomeClimate]>,
    pub accessor_min_y: i32,
    pub accessor_height: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "{set}: dimension_origin places at the spawn chunk when the noise settings name a spawn_target, and there is no spawn finder yet"
)]
pub struct OriginNeedsSpawn {
    pub set: ResourceLocationBuf,
}

pub fn origin_needs_spawn(
    tables: &DimensionStructureTables,
    router: &NoiseRouter,
) -> Result<(), OriginNeedsSpawn> {
    if !router.has_spawn_target {
        return Ok(());
    }
    let origin = tables
        .live
        .iter()
        .filter_map(|(set, _)| frozen_set(&tables.frozen, *set))
        .find(|set| matches!(set.placement, StructurePlacement::DimensionOrigin {}));
    match origin {
        Some(set) => Err(OriginNeedsSpawn {
            set: set.id.clone(),
        }),
        None => Ok(()),
    }
}

fn first_free_kind(name: HeightmapName) -> HeightmapKinds {
    match name {
        HeightmapName::WorldSurfaceWg | HeightmapName::WorldSurface => HeightmapKinds::SURFACE,
        _ => HeightmapKinds::SOLID,
    }
}

fn frozen_set(frozen: &FrozenStructures, set: SetId) -> Option<&FrozenSet> {
    frozen.sets.get(usize::from(set.0))
}

pub struct StructureIndex {
    inputs: IndexInputs,
    rings: RingSets,
}

impl StructureIndex {
    pub fn new(inputs: IndexInputs) -> Result<StructureIndex, OriginNeedsSpawn> {
        origin_needs_spawn(&inputs.tables, &inputs.terrain.router)?;
        let rings = ring_sets(
            &inputs.tables,
            inputs.seed,
            &inputs.terrain.router,
            &inputs.biomes,
        );
        Ok(StructureIndex { inputs, rings })
    }

    #[must_use]
    pub fn has_live_sets(&self) -> bool {
        !self.inputs.tables.live.is_empty()
    }

    #[must_use]
    pub fn structure(&self, id: StructureId) -> Option<&FrozenStructure> {
        self.inputs.tables.frozen.structure(id)
    }

    #[must_use]
    pub fn structure_named(&self, name: &ResourceLocationBuf) -> Option<StructureId> {
        self.inputs.tables.frozen.structure_ids.get(name).copied()
    }

    #[must_use]
    pub fn piece_context(&self, structure: StructureId) -> PieceContext<'_> {
        PieceContext {
            frozen: &self.inputs.tables.frozen,
            structure,
        }
    }

    pub fn frozen(&self) -> &FrozenStructures {
        &self.inputs.tables.frozen
    }

    pub fn rings(&self, set: SetId) -> Option<&[ColumnPos]> {
        self.rings
            .iter()
            .find(|(ring_set, _)| *ring_set == set)
            .map(|(_, positions)| positions.as_slice())
    }

    pub fn gate(&self, set: SetId, pos: ColumnPos) -> bool {
        let Some(frozen_set) = frozen_set(&self.inputs.tables.frozen, set) else {
            return false;
        };
        let excluding = frozen_set.exclusion.map(|(other, _)| other);
        let excluded = |test| excluding.is_some_and(|other| self.gate(other, test));
        match &frozen_set.placement {
            StructurePlacement::RandomSpread { .. } => SpreadPlacement::of(&frozen_set.placement)
                .is_some_and(|spread| spread.is_structure_chunk(self.inputs.seed, pos, excluded)),
            StructurePlacement::ConcentricRings { spreading, .. } => {
                self.rings(set)
                    .is_some_and(|positions| positions.contains(&pos))
                    && frequency_gate(
                        self.inputs.seed,
                        spreading.salt.0,
                        spreading.frequency.0 as f32,
                        spreading.frequency_reduction_method,
                        pos,
                    )
                    && !frozen_set
                        .exclusion
                        .is_some_and(|(_, range)| excluded_in_range(range, pos, excluded))
            }
            StructurePlacement::DimensionOrigin {} => pos == ColumnPos::new(0, 0),
        }
    }

    fn view(&self, aquifer: AquiferMemory) -> View<'_> {
        View {
            index: self,
            probe: HeightProbe {
                ws: Workspace::new(),
                lattice: ProbeLattice::default(),
                aquifer,
            },
            columns: HashMap::new(),
        }
    }

    fn context<'a, 'v>(
        &'a self,
        view: &'a mut View<'v>,
        chunk: ColumnPos,
        structure: StructureId,
    ) -> Option<Context<'a, View<'v>>> {
        Some(Context {
            frozen: &self.inputs.tables.frozen,
            structure: self.inputs.tables.frozen.structure(structure)?,
            chunk,
            seed: self.inputs.seed,
            height: self.height_context(),
            accessor_min_y: self.inputs.accessor_min_y,
            accessor_height: self.inputs.accessor_height,
            world: view,
        })
    }

    pub fn site(&self, chunk: ColumnPos, structure: StructureId) -> Option<Site> {
        self.site_in(&mut self.view(AquiferMemory::default()), chunk, structure)
    }

    fn site_in(
        &self,
        view: &mut View<'_>,
        chunk: ColumnPos,
        structure: StructureId,
    ) -> Option<Site> {
        site(&mut self.context(view, chunk, structure)?)
    }

    pub fn start_of(&self, chunk: ColumnPos, structure: StructureId) -> Option<Start> {
        let mut view = self.view(AquiferMemory::default());
        let site = self
            .site_in(&mut view, chunk, structure)
            .filter(|site| site.biome_ok)?;
        let pieces = layout(&mut self.context(&mut view, chunk, structure)?, site);
        Start::new(&self.inputs.tables.frozen, structure, pieces)
    }

    fn gated_chunks(&self, min: ColumnPos, max: ColumnPos) -> Vec<GatedChunk> {
        let frozen = &self.inputs.tables.frozen;
        let mut gated = Vec::new();
        let mut candidates = Vec::new();
        for (order, (set, _)) in self.inputs.tables.live.iter().enumerate() {
            candidates.clear();
            let Some(frozen_set) = frozen_set(frozen, *set) else {
                continue;
            };
            let placement = &frozen_set.placement;
            match placement {
                StructurePlacement::RandomSpread { .. } => match SpreadPlacement::of(placement) {
                    Some(spread) if spread.spacing > 0 => {
                        for grid_x in
                            min.x.div_euclid(spread.spacing)..=max.x.div_euclid(spread.spacing)
                        {
                            for grid_z in
                                min.z.div_euclid(spread.spacing)..=max.z.div_euclid(spread.spacing)
                            {
                                candidates.push(spread.potential_chunk(
                                    self.inputs.seed,
                                    ColumnPos::new(
                                        grid_x * spread.spacing,
                                        grid_z * spread.spacing,
                                    ),
                                ));
                            }
                        }
                    }
                    _ => {
                        for x in min.x..=max.x {
                            for z in min.z..=max.z {
                                candidates.push(ColumnPos::new(x, z));
                            }
                        }
                    }
                },
                StructurePlacement::ConcentricRings { .. } => {
                    if let Some(positions) = self.rings(*set) {
                        candidates.extend_from_slice(positions);
                    }
                }
                StructurePlacement::DimensionOrigin {} => {
                    candidates.push(ColumnPos::new(0, 0));
                }
            }
            for &pos in &candidates {
                if (min.x..=max.x).contains(&pos.x)
                    && (min.z..=max.z).contains(&pos.z)
                    && self.gate(*set, pos)
                {
                    gated.push(GatedChunk {
                        chunk: pos,
                        order,
                        set: *set,
                    });
                }
            }
        }
        gated.sort_unstable_by_key(|gated| (gated.chunk.x, gated.chunk.z, gated.order));
        gated
    }

    fn start_in(&self, view: &mut View<'_>, set: SetId, chunk: ColumnPos) -> Option<Start> {
        let frozen = &self.inputs.tables.frozen;
        let (structure, site) = self.selected_site(view, set, chunk)?;
        let pieces = layout(&mut self.context(view, chunk, structure)?, site);
        Start::new(frozen, structure, pieces)
    }

    pub fn places_in(&self, steps: &Range<usize>) -> bool {
        let frozen = &self.inputs.tables.frozen;
        self.inputs.tables.live.iter().any(|(_, structures)| {
            structures.iter().any(|id| {
                frozen
                    .structure(*id)
                    .is_some_and(|structure| steps.contains(&(structure.step as usize)))
            })
        })
    }

    pub fn tile_starts(&self, tile: StartTile) -> Vec<(ColumnPos, Start)> {
        let mut view = self.view(AquiferMemory::default());
        let mut starts = Vec::new();
        for chunk in tile.chunks() {
            for (set, _) in &self.inputs.tables.live {
                if self.gate(*set, chunk)
                    && let Some(start) = self.start_in(&mut view, *set, chunk)
                {
                    starts.push((chunk, start));
                }
            }
        }
        starts
    }

    pub fn reaching<'a>(
        &self,
        column: ColumnPos,
        tile: impl FnMut(StartTile) -> &'a [(ColumnPos, Start)],
    ) -> Vec<(ColumnPos, Start)> {
        self.reaching_where(column, tile, |_| true)
    }

    pub fn reaching_where<'a>(
        &self,
        column: ColumnPos,
        tile: impl FnMut(StartTile) -> &'a [(ColumnPos, Start)],
        keep: impl Fn(&Start) -> bool,
    ) -> Vec<(ColumnPos, Start)> {
        if self.inputs.tables.live.is_empty() {
            return Vec::new();
        }
        let footprint = footprint(column);
        let mut starts: Vec<(ColumnPos, Start)> = StartTile::reaching(column)
            .into_iter()
            .flat_map(tile)
            .filter(|(chunk, start)| {
                chunk.chebyshev_distance(column) <= MAX_STRUCTURE_DISTANCE
                    && start.bounds.intersects(footprint)
                    && keep(start)
            })
            .cloned()
            .collect();
        self.in_step_order(&mut starts);
        starts
    }

    pub fn starts_reaching(&self, column: ColumnPos) -> Vec<(ColumnPos, Start)> {
        self.starts_reaching_each(&[column])
            .into_iter()
            .next()
            .unwrap_or_default()
    }

    pub fn starts_reaching_each(&self, columns: &[ColumnPos]) -> Vec<Vec<(ColumnPos, Start)>> {
        let radius = MAX_STRUCTURE_DISTANCE;
        let corner = |pick: fn(i32, i32) -> i32| {
            columns
                .iter()
                .copied()
                .reduce(|a, b| ColumnPos::new(pick(a.x, b.x), pick(a.z, b.z)))
        };
        let (Some(min), Some(max)) = (corner(i32::min), corner(i32::max)) else {
            return Vec::new();
        };
        let mut view = self.view(AquiferMemory::default());
        let window: Vec<(ColumnPos, Start)> = self
            .gated_chunks(
                ColumnPos::new(min.x.saturating_sub(radius), min.z.saturating_sub(radius)),
                ColumnPos::new(max.x.saturating_add(radius), max.z.saturating_add(radius)),
            )
            .into_iter()
            .filter_map(|gated| {
                let start = self.start_in(&mut view, gated.set, gated.chunk)?;
                Some((gated.chunk, start))
            })
            .collect();
        let reaching = |&column: &ColumnPos| {
            let footprint = footprint(column);
            let mut starts: Vec<(ColumnPos, Start)> = window
                .iter()
                .filter(|(chunk, start)| {
                    chunk.chebyshev_distance(column) <= radius && start.bounds.intersects(footprint)
                })
                .cloned()
                .collect();
            self.in_step_order(&mut starts);
            starts
        };
        columns.iter().map(reaching).collect()
    }

    fn step_key(
        &self,
        chunk: ColumnPos,
        start: &Start,
    ) -> (Option<(DecorationStep, u32)>, i32, i32) {
        let step = self
            .inputs
            .tables
            .frozen
            .structure(start.structure)
            .map(|structure| (structure.step, structure.step_index));
        (step, chunk.x, chunk.z)
    }

    fn in_step_order(&self, starts: &mut [(ColumnPos, Start)]) {
        starts.sort_by_key(|(chunk, start)| self.step_key(*chunk, start));
    }

    #[must_use]
    pub fn placed_in(&self, start: &Start, steps: &Range<usize>) -> bool {
        self.inputs
            .tables
            .frozen
            .structure(start.structure)
            .is_some_and(|structure| steps.contains(&(structure.step as usize)))
    }

    #[must_use]
    pub fn adapts_terrain(&self, start: &Start) -> bool {
        self.inputs
            .tables
            .frozen
            .structure(start.structure)
            .is_some_and(|structure| structure.adaptation != TerrainAdaptation::None)
    }

    pub fn beard_from<'a>(
        &self,
        column: ColumnPos,
        starts: impl IntoIterator<Item = &'a Start>,
    ) -> Option<Beard> {
        let frozen = &self.inputs.tables.frozen;
        let adapted = starts.into_iter().filter_map(|start| {
            let adaptation = frozen.structure(start.structure)?.adaptation;
            Some((adaptation, start))
        });
        let pieces = adapted.flat_map(|(adaptation, start)| {
            start.pieces.iter().map(move |piece| {
                let beard_piece = match piece {
                    Piece::Jigsaw(piece) => BeardPiece {
                        bounds: piece.bounds.block_box(),
                        projection: piece.projection,
                        ground_level_delta: piece.ground_level_delta,
                        junctions: piece.junctions.iter().map(junction_point as JunctionMap),
                    },
                    Piece::DesertPyramid(_)
                    | Piece::JungleTemple(_)
                    | Piece::SwampHut(_)
                    | Piece::BuriedTreasure(_)
                    | Piece::Fortress(_)
                    | Piece::Shipwreck(_)
                    | Piece::OceanRuin(_)
                    | Piece::RuinedPortal(_)
                    | Piece::OceanMonument(_)
                    | Piece::Mineshaft(_)
                    | Piece::Igloo(_)
                    | Piece::NetherFossil(_)
                    | Piece::Stronghold(_)
                    | Piece::EndCity(_)
                    | Piece::WoodlandMansion(_) => BeardPiece {
                        bounds: piece.bounds().block_box(),
                        projection: Projection::Rigid,
                        ground_level_delta: 0,
                        junctions: [].iter().map(junction_point as JunctionMap),
                    },
                };
                (adaptation, beard_piece)
            })
        });
        let beard = Beard::collect(column, pieces);
        beard.affected.is_some().then_some(beard)
    }

    fn height_context(&self) -> HeightContext {
        let noise = extent(&self.inputs.terrain.router);
        let min_y = noise.min_y.max(self.inputs.accessor_min_y);
        HeightContext {
            min_y,
            depth: noise.depth.min(self.inputs.accessor_height),
            sea_level: noise.sea_level,
        }
    }

    pub fn selected(&self, set: SetId, chunk: ColumnPos) -> Option<StructureId> {
        self.selected_site(&mut self.view(AquiferMemory::default()), set, chunk)
            .map(|(structure, _)| structure)
    }

    fn selected_site(
        &self,
        view: &mut View<'_>,
        set: SetId,
        chunk: ColumnPos,
    ) -> Option<(StructureId, Site)> {
        let frozen = &self.inputs.tables.frozen;
        let mut accepted = None;
        let structure = select_with_removal(
            self.inputs.seed,
            chunk,
            &frozen_set(frozen, set)?.entries,
            |structure| {
                accepted = self
                    .site_in(view, chunk, structure)
                    .filter(|site| site.biome_ok);
                accepted.is_some()
            },
        )?;
        Some((structure, accepted?))
    }

    pub fn noise_biomes(&self) -> impl FnMut(IVec3) -> Option<u16> + '_ {
        let mut view = self.view(AquiferMemory::default());
        move |block| view.biome_at(block)
    }

    pub fn locate(&self, origin: IVec3, wanted: &[StructureId]) -> Option<(IVec3, StructureId)> {
        let mut placements: Vec<LocatePlacement<'_>> = Vec::new();
        for &structure in wanted {
            for (set, structures) in &self.inputs.tables.live {
                if !structures.contains(&structure) {
                    continue;
                }
                match placements.iter_mut().find(|entry| entry.set == *set) {
                    Some(entry) => {
                        if !entry.structures.contains(&structure) {
                            entry.structures.push(structure);
                        }
                    }
                    None => placements.extend(frozen_set(&self.inputs.tables.frozen, *set).map(
                        |frozen_set| LocatePlacement {
                            set: *set,
                            placement: &frozen_set.placement,
                            structures: vec![structure],
                        },
                    )),
                }
            }
        }
        let mut view = self.view(AquiferMemory::default());
        locate(
            self.inputs.seed,
            origin,
            MAX_SEARCH_RADIUS,
            &placements,
            |set| self.rings(set),
            |set, chunk, structure| {
                self.gate(set, chunk)
                    && self
                        .selected_site(&mut view, set, chunk)
                        .is_some_and(|(selected, _)| selected == structure)
            },
        )
    }
}

fn ring_sets(
    tables: &DimensionStructureTables,
    seed: i64,
    router: &NoiseRouter,
    biomes: &BiomeLookup,
) -> RingSets {
    let frozen = &tables.frozen;
    tables
        .live
        .iter()
        .filter_map(|(set, _)| {
            let frozen_set = frozen_set(frozen, *set)?;
            let StructurePlacement::ConcentricRings {
                distance,
                spread,
                count,
                ..
            } = &frozen_set.placement
            else {
                return None;
            };
            let preferred = frozen_set.preferred_biomes.as_ref()?;
            let find =
                |ws: &mut Workspace, initial: ColumnPos, fork: &mut LegacyRandom| match biomes {
                    BiomeLookup::MultiNoise(table) => {
                        scan_biome_window(initial, fork, |quart_x, quart_z, side| {
                            plane_admits(router, ws, table, quart_x, quart_z, side, preferred)
                        })
                    }
                    BiomeLookup::Fixed(biome) => preferred
                        .contains(usize::from(*biome))
                        .then(|| fixed_biome_window(initial, fork)),
                    BiomeLookup::TheEnd(end) => {
                        scan_biome_window(initial, fork, |quart_x, quart_z, side| {
                            (0..side * side)
                                .map(|at| {
                                    let quart =
                                        IVec3::new(quart_x + at % side, 0, quart_z + at / side);
                                    preferred.contains(end.at(router, ws, quart) as usize)
                                })
                                .collect()
                        })
                    }
                    BiomeLookup::None => None,
                };
            let positions = ring_starts(seed, distance.0, spread.0, count.0)
                .into_par_iter()
                .map_init(Workspace::new, |ws, (initial, mut fork)| {
                    find(ws, initial, &mut fork).unwrap_or(initial)
                })
                .collect();
            Some((*set, positions))
        })
        .collect()
}

fn plane_admits(
    router: &NoiseRouter,
    ws: &mut Workspace,
    table: &MultiNoiseBiomeTable,
    quart_x: i32,
    quart_z: i32,
    side: i32,
    preferred: &BiomeMask,
) -> Vec<bool> {
    let cells = (side * side) as usize;
    let volume = SampleGrid::new(
        IVec3::new(side, 1, side),
        IVec3::new(quart_x * 4, 0, quart_z * 4),
        IVec3::splat(4),
    );
    let mut values = vec![0.0f32; CLIMATE_ROOTS.len() * cells];
    router.fill_climate(ws, &volume, &mut values);
    let mut cursor = table.cursor();
    target_points(&values, cells)
        .map(|target| {
            cursor
                .find_planar_value(target)
                .is_some_and(|&biome| preferred.contains(usize::from(biome)))
        })
        .collect()
}

fn target_points(values: &[f32], cells: usize) -> impl Iterator<Item = TargetPoint> + '_ {
    let mut rows = values.chunks_exact(cells.max(1));
    let mut row = || rows.next().unwrap_or_default();
    let (temperature, humidity, continentalness, erosion, depth, weirdness) =
        (row(), row(), row(), row(), row(), row());
    temperature
        .iter()
        .zip(humidity)
        .zip(continentalness)
        .zip(erosion)
        .zip(depth)
        .zip(weirdness)
        .map(
            |(((((temperature, humidity), continentalness), erosion), depth), weirdness)| {
                TargetPoint::new(
                    *temperature,
                    *humidity,
                    *continentalness,
                    *erosion,
                    *depth,
                    *weirdness,
                )
            },
        )
}

struct View<'a> {
    index: &'a StructureIndex,
    probe: HeightProbe,
    columns: HashMap<(i32, i32), Vec<VoxelId>>,
}

impl SiteWorld for View<'_> {
    fn biome_at(&mut self, block: IVec3) -> Option<u16> {
        match &self.index.inputs.biomes {
            BiomeLookup::MultiNoise(table) => {
                let target = climate_target_at(
                    &self.index.inputs.terrain.router,
                    &mut self.probe.ws,
                    block.x >> 2,
                    block.y >> 2,
                    block.z >> 2,
                );
                table.biome_at(target).map(u16::from)
            }
            BiomeLookup::Fixed(biome) => Some(*biome),
            BiomeLookup::TheEnd(end) => Some(end.at(
                &self.index.inputs.terrain.router,
                &mut self.probe.ws,
                block >> 2,
            )),
            BiomeLookup::None => None,
        }
    }

    fn column_admits(
        &mut self,
        x: i32,
        z: i32,
        min_block_y: i32,
        max_block_y: i32,
        biomes: &BiomeMask,
    ) -> bool {
        let min_quart_y = min_block_y >> 2;
        let max_quart_y = max_block_y >> 2;
        let table = match &self.index.inputs.biomes {
            BiomeLookup::MultiNoise(table) => table,
            BiomeLookup::Fixed(biome) => return biomes.contains(usize::from(*biome)),
            BiomeLookup::TheEnd(end) => {
                return (min_quart_y..=max_quart_y).any(|quart_y| {
                    let quart = IVec3::new(x >> 2, quart_y, z >> 2);
                    biomes.contains(end.at(
                        &self.index.inputs.terrain.router,
                        &mut self.probe.ws,
                        quart,
                    ) as usize)
                });
            }
            BiomeLookup::None => return false,
        };
        let cells = (max_quart_y - min_quart_y + 1) as usize;
        let volume = SampleGrid::new(
            IVec3::new(1, cells as i32, 1),
            IVec3::new((x >> 2) * 4, min_quart_y * 4, (z >> 2) * 4),
            IVec3::splat(4),
        );
        let mut values = vec![0.0f32; CLIMATE_ROOTS.len() * cells];
        self.index
            .inputs
            .terrain
            .router
            .fill_climate(&mut self.probe.ws, &volume, &mut values);
        target_points(&values, cells).any(|target| {
            table
                .biome_at(target)
                .is_some_and(|biome| biomes.contains(usize::from(biome)))
        })
    }

    fn all_biomes_within(&mut self, centre: IVec3, radius: i32, biomes: &BiomeMask) -> bool {
        let lo: IVec3 = (centre - IVec3::splat(radius)) >> 2;
        let hi: IVec3 = (centre + IVec3::splat(radius)) >> 2;
        let table = match &self.index.inputs.biomes {
            BiomeLookup::MultiNoise(table) => table,
            BiomeLookup::Fixed(biome) => return biomes.contains(usize::from(*biome)),
            BiomeLookup::TheEnd(end) => {
                return (lo.x..=hi.x).all(|x| {
                    (lo.y..=hi.y).all(|y| {
                        (lo.z..=hi.z).all(|z| {
                            let quart = IVec3::new(x, y, z);
                            biomes.contains(end.at(
                                &self.index.inputs.terrain.router,
                                &mut self.probe.ws,
                                quart,
                            ) as usize)
                        })
                    })
                });
            }
            BiomeLookup::None => return false,
        };
        let size = hi - lo + IVec3::ONE;
        let cells = (size.x * size.y * size.z) as usize;
        let volume = SampleGrid::new(size, lo * 4, IVec3::splat(4));
        let mut values = vec![0.0f32; CLIMATE_ROOTS.len() * cells];
        self.index
            .inputs
            .terrain
            .router
            .fill_climate(&mut self.probe.ws, &volume, &mut values);
        target_points(&values, cells).all(|target| {
            table
                .biome_at(target)
                .is_some_and(|biome| biomes.contains(usize::from(biome)))
        })
    }

    fn free_height(&mut self, x: i32, z: i32, heightmap: HeightmapName) -> i32 {
        let predicates = &self.index.inputs.predicates;
        let kind = first_free_kind(heightmap);
        base_height(
            &self.index.inputs.terrain,
            &mut self.probe,
            |state| predicates.get(state).contains(kind),
            x,
            z,
            self.index.inputs.accessor_min_y,
            self.index.inputs.accessor_height,
        )
    }

    fn base_column(&mut self, x: i32, z: i32) -> BaseColumn<'_> {
        let index = self.index;
        let min_y = index
            .inputs
            .terrain
            .router
            .noise
            .min_y
            .max(index.inputs.accessor_min_y);
        let states = self.columns.entry((x, z)).or_insert_with(|| {
            base_column(
                &index.inputs.terrain,
                &mut self.probe,
                x,
                z,
                index.inputs.accessor_min_y,
                index.inputs.accessor_height,
            )
            .states
        });
        BaseColumn {
            min_y,
            states,
            air: index.inputs.world.air,
        }
    }

    fn opaque(&self, state: VoxelId, heightmap: HeightmapName) -> bool {
        self.index
            .inputs
            .predicates
            .get(state)
            .contains(heightmap_kind(heightmap))
    }

    fn states(&self) -> &WorldStates {
        &self.index.inputs.world
    }

    fn cold_enough_to_snow(&mut self, pos: IVec3, sea_level: i32) -> bool {
        let Some(biome) = self.biome_at(pos) else {
            return false;
        };
        self.index
            .inputs
            .climate
            .get(usize::from(biome))
            .is_some_and(|climate| temperature(climate, pos.into(), sea_level) < RAIN_TEMPERATURE)
    }
}
