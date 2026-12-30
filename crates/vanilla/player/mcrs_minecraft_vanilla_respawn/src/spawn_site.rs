use core::task::Poll;

use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::system::{Query, Res, SystemParam};
use glam::DVec3;
use mcrs_minecraft_collision_query::Tables;
use mcrs_minecraft_collision_table::BlockWorld;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_engine_channel::SearchTop;
use mcrs_minecraft_engine_column_lifecycle::HotTicket;
use mcrs_minecraft_engine_columns::ColumnStoreLink;
use mcrs_minecraft_engine_dimension::{
    Dimension, DimensionLabel, DimensionTypeConfig, GameRules, RunningDimension, RunningDimensions,
};
use mcrs_minecraft_engine_section::{ColumnIndex, ColumnSlot, DimensionView, WorldView};
use mcrs_minecraft_engine_shared::{DefaultGameMode, SavedSpawn};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_heightmap::{MotionHeightmap, SolidHeightmap, SurfaceHeightmap};
use mcrs_minecraft_motion_state::Transform;
use mcrs_voxel::{BlockPos, ColumnPos};

use crate::spawn_blocks::{SpawnBlocks, SpawnColumnHeights, lower_face_centre};

const MAX_SEARCH_RADIUS: u32 = 15;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Respawn {
    pub(crate) dimension: Entity,
    pub(crate) transform: Transform,
    pub(crate) search: SpawnSearch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpawnSearch {
    Done,
    InTarget,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum ArrivedSpawn {
    Elsewhere,
    Waiting,
    At(Transform),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SpawnColumns {
    pub(crate) low: ColumnPos,
    pub(crate) high: ColumnPos,
}

impl SpawnColumns {
    pub(crate) fn columns(self) -> impl Iterator<Item = ColumnPos> {
        let Self { low, high } = self;
        (low.z..=high.z).flat_map(move |z| (low.x..=high.x).map(move |x| ColumnPos::new(x, z)))
    }
}

#[derive(SystemParam)]
pub(crate) struct SpawnSite<'w, 's> {
    saved: Option<Res<'w, SavedSpawn>>,
    running: Option<Res<'w, RunningDimensions>>,
    own: Option<Res<'w, DimensionLabel>>,
    default_mode: Option<Res<'w, DefaultGameMode>>,
    rules: Res<'w, GameRules>,
    tables: Option<Res<'w, Baked<Tables>>>,
    dimension: Query<
        'w,
        's,
        (Entity, &'static DimensionTypeConfig, &'static ColumnIndex),
        With<Dimension>,
    >,
    world: WorldView<'w, 's>,
    store: Option<Res<'w, ColumnStoreLink>>,
    columns: Query<
        'w,
        's,
        (
            &'static MotionHeightmap,
            &'static SurfaceHeightmap,
            &'static SolidHeightmap,
        ),
    >,
}

impl SpawnSite<'_, '_> {
    pub(crate) fn world_spawn(&self) -> Option<Respawn> {
        let target = self.respawn_dimension()?;
        let placed = self.is_own(target).then(|| self.placement()).flatten();
        let (translation, search) = match placed {
            Some(translation) => (translation, SpawnSearch::Done),
            None => (self.spawn_centre(), SpawnSearch::InTarget),
        };
        Some(Respawn {
            dimension: target.label,
            transform: Transform {
                translation,
                rotation: self
                    .saved
                    .as_deref()
                    .map(SavedSpawn::rotation)
                    .unwrap_or_default(),
            },
            search,
        })
    }

    pub(crate) fn arrived_spawn(&self) -> ArrivedSpawn {
        let Some(target) = self.respawn_dimension() else {
            return ArrivedSpawn::Elsewhere;
        };
        if !self.is_own(target) {
            return ArrivedSpawn::Elsewhere;
        }
        self.placement()
            .map_or(ArrivedSpawn::Waiting, |translation| {
                ArrivedSpawn::At(Transform {
                    translation,
                    rotation: self
                        .saved
                        .as_deref()
                        .map(SavedSpawn::rotation)
                        .unwrap_or_default(),
                })
            })
    }

    pub(crate) fn join_hold(&self) -> HotTicket {
        let center = ColumnPos::from(spawn_block(self.saved.as_deref()));
        let SpawnColumns { low, high } = self.join_columns();
        HotTicket::new(
            center,
            center
                .chebyshev_distance(low)
                .max(center.chebyshev_distance(high)),
        )
    }

    pub(crate) fn spawn_hold(&self) -> Option<HotTicket> {
        let target = self.respawn_dimension()?;
        self.is_own(target).then(|| self.join_hold())
    }

    fn spawn_centre(&self) -> DVec3 {
        self.saved
            .as_deref()
            .map_or(DVec3::new(0.5, 0.0, 0.5), SavedSpawn::bottom_centre)
    }

    fn join_columns(&self) -> SpawnColumns {
        let spawn = spawn_block(self.saved.as_deref());
        let radius = i32::try_from(self.search_radius()).unwrap_or(0);
        SpawnColumns {
            low: ColumnPos::from(BlockPos::new(
                spawn.x.saturating_sub(radius),
                0,
                spawn.z.saturating_sub(radius),
            )),
            high: ColumnPos::from(BlockPos::new(
                spawn.x.saturating_add(radius),
                0,
                spawn.z.saturating_add(radius),
            )),
        }
    }

    pub(crate) fn placement(&self) -> Option<DVec3> {
        if self.default_mode() == GameMode::Spectator {
            return Some(self.spawn_centre());
        }
        self.is_loaded()
            .then(|| self.adjusted(spawn_block(self.saved.as_deref())))
    }

    fn is_own(&self, dimension: &RunningDimension) -> bool {
        self.own.as_deref().map(|own| own.0) == Some(dimension.label)
    }

    fn is_loaded(&self) -> bool {
        let Ok((_, _, index)) = self.dimension.single() else {
            return false;
        };
        self.join_columns().columns().all(|column| {
            let can_land = self
                .store
                .as_deref()
                .is_some_and(|store| store.can_land(column));
            !can_land
                || index
                    .get(&column)
                    .is_some_and(|slot| self.columns.contains(slot.entity))
        })
    }

    pub(crate) fn first_spawn_in(
        &self,
        column: ColumnPos,
        top: SearchTop,
    ) -> Poll<Option<BlockPos>> {
        let Ok((dimension, config, index)) = self.dimension.single() else {
            return Poll::Ready(None);
        };
        let can_land = |store: &ColumnStoreLink| store.can_land(column);
        if !self.store.as_deref().is_some_and(can_land) {
            return Poll::Ready(None);
        }
        let landed = |slot: &ColumnSlot| self.columns.contains(slot.entity);
        if !index.get(&column).is_some_and(landed) {
            return Poll::Pending;
        }
        let view = self.world.get(dimension);
        let blocks = view
            .as_ref()
            .and_then(|view| self.spawn_blocks(view, config));
        Poll::Ready(blocks.and_then(|blocks| {
            let corner = column.min_block(0);
            let mut block_columns =
                (0..16).flat_map(|x| (0..16).map(move |z| (corner.x + x, corner.z + z)));
            block_columns.find_map(|(x, z)| {
                let heights = self.heights(index, x, z)?;
                let motion = match top {
                    SearchTop::Heightmap => heights.motion,
                    SearchTop::Height(height) => height,
                };
                blocks.above_full_top(x, z, SpawnColumnHeights { motion, ..heights })
            })
        }))
    }

    fn spawn_blocks<'a>(
        &'a self,
        view: &'a DimensionView<'a>,
        config: &DimensionTypeConfig,
    ) -> Option<SpawnBlocks<'a, DimensionView<'a>>> {
        let tables: &Tables = self.tables.as_deref()?;
        Some(SpawnBlocks {
            world: BlockWorld {
                blocks: view,
                table: &tables.collision,
            },
            tables,
            min_y: config.min_y,
            max_y: config.max_y(),
        })
    }

    fn respawn_dimension(&self) -> Option<&RunningDimension> {
        self.running.as_deref()?.world_spawn()
    }

    fn default_mode(&self) -> GameMode {
        self.default_mode
            .as_deref()
            .map_or(GameMode::default(), |mode| mode.0)
    }

    fn adjusted(&self, spawn: BlockPos) -> DVec3 {
        let centre = lower_face_centre(spawn);
        let Ok((dimension, config, index)) = self.dimension.single() else {
            return centre;
        };
        let view = self.world.get(dimension);
        let Some(blocks) = view
            .as_ref()
            .and_then(|view| self.spawn_blocks(view, config))
        else {
            return centre;
        };
        let height_fix = || blocks.height_fix(spawn);
        if self.default_mode() == GameMode::Adventure {
            return height_fix().unwrap_or(centre);
        }
        let radius = self.search_radius();
        square(radius)
            .find_map(|(dx, dz)| {
                let x = spawn.x.checked_add(dx)?;
                let z = spawn.z.checked_add(dz)?;
                blocks.column(x, z, self.heights(index, x, z)?)
            })
            .or_else(height_fix)
            .unwrap_or(centre)
    }

    fn search_radius(&self) -> u32 {
        let radius = self.rules.get(GameRule::RespawnRadius);
        u32::try_from(radius).unwrap_or(0).min(MAX_SEARCH_RADIUS)
    }

    fn heights(&self, index: &ColumnIndex, x: i32, z: i32) -> Option<SpawnColumnHeights> {
        let column = index.get(&ColumnPos::from(BlockPos::new(x, 0, z)))?;
        let (motion, surface, floor) = self.columns.get(column.entity).ok()?;
        let local_x = usize::try_from(x & 15).ok()?;
        let local_z = usize::try_from(z & 15).ok()?;
        let highest_block = |first_free: i32| first_free.saturating_sub(1);
        Some(SpawnColumnHeights {
            motion: highest_block(motion.0.get(local_x, local_z)),
            surface: highest_block(surface.0.get(local_x, local_z)),
            ocean_floor: highest_block(floor.0.get(local_x, local_z)),
        })
    }
}

fn spawn_block(saved: Option<&SavedSpawn>) -> BlockPos {
    saved.map_or(BlockPos::new(0, 0, 0), |saved| {
        let [x, y, z] = saved.0.pos;
        BlockPos::new(x, y, z)
    })
}

fn square(radius: u32) -> impl Iterator<Item = (i32, i32)> {
    let side = radius * 2 + 1;
    let count = side * side;
    let start = radius * side + radius;
    let offset = i32::try_from(radius).unwrap_or(0);
    (0..count).filter_map(move |step| {
        let index = (start + step) % count;
        let dx = i32::try_from(index % side).ok()? - offset;
        let dz = i32::try_from(index / side).ok()? - offset;
        Some((dx, dz))
    })
}
