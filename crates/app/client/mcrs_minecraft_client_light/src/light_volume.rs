use std::ops::RangeInclusive;
use std::sync::Arc;

use crate::light_color_plugin::LightColorPlugin;
use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_client_options::VIEW_DISTANCE_RANGE;
use mcrs_minecraft_light_color::colors::LightColors;
use mcrs_minecraft_light_color::layout::{
    Emitter, PackedBrick, lanes, neighbours, pack, reaching_types,
};
use mcrs_minecraft_light_color::region::section_bricks;
use mcrs_minecraft_light_engine::block::LightRegistry;
use mcrs_minecraft_light_engine::block_light::block_light_registry;
use mcrs_minecraft_light_engine::level::LightBounds;
use mcrs_minecraft_light_render::{
    LightVolumeRenderPlugin, VolumeCommand, VolumeQueue, VolumeSettings,
};
use mcrs_minecraft_render_frame::CameraOrigin;
use mcrs_voxel::{ColumnPos, SectionPos};

use mcrs_minecraft_client_column::{Column, Columns, StoredBlocks};
use mcrs_minecraft_client_column_cache::{ClientTerrainSet, ColumnChange, ColumnStore};
use mcrs_minecraft_volume::ColumnLayout;

#[derive(Message)]
pub struct Unsettled;

pub struct LightVolumePlugin {
    pub radius: u8,
    pub view_distance: u8,
    pub sections_per_frame: u32,
    pub bricks_per_frame: usize,
}

impl Default for LightVolumePlugin {
    #[cfg(not(target_family = "wasm"))]
    fn default() -> Self {
        Self {
            radius: 10,
            view_distance: *VIEW_DISTANCE_RANGE.end(),
            sections_per_frame: 8,
            bricks_per_frame: 512,
        }
    }

    #[cfg(target_family = "wasm")]
    fn default() -> Self {
        Self {
            radius: 6,
            view_distance: *VIEW_DISTANCE_RANGE.end(),
            sections_per_frame: 2,
            bricks_per_frame: 16,
        }
    }
}

impl Plugin for LightVolumePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(LightColorPlugin)
            .add_plugins(LightVolumeRenderPlugin {
                settings: VolumeSettings {
                    radius: self.radius,
                    view_distance: self.view_distance,
                    sections_per_frame: self.sections_per_frame,
                },
            })
            .insert_resource(BricksPerFrame(self.bricks_per_frame))
            .init_resource::<LightVolumeFeed>()
            .add_message::<Unsettled>()
            .add_systems(
                Update,
                (
                    feed_light_volume.run_if(resource_exists::<ColumnStore>),
                    report_unsettled.run_if(unsettled),
                )
                    .chain()
                    .in_set(ClientTerrainSet::Build),
            );
    }
}

#[derive(Resource)]
struct BricksPerFrame(usize);

#[derive(Resource, Default)]
pub struct LightVolumeFeed {
    active: bool,
    generation: u64,
    extent: Option<ColumnLayout>,
    camera: ColumnPos,
    emitters: HashMap<ColumnPos, Vec<i32>>,
    built: HashMap<IVec3, Vec<Emitter>>,
    to_build: HashSet<IVec3>,
    building: HashMap<IVec3, Task<PackedBrick>>,
    dirty: HashSet<IVec3>,
    evicting: Vec<IVec3>,
}

#[derive(Clone, Copy, Debug)]
struct Scope {
    camera: IVec3,
    radius: i32,
    extent: ColumnLayout,
}

impl Scope {
    fn columns_from_camera(&self, column: ColumnPos) -> i32 {
        (column.x - self.camera.x)
            .abs()
            .max((column.z - self.camera.z).abs())
    }

    fn max_y(&self) -> i32 {
        self.extent.min_section_y() + self.extent.sections().get() as i32 - 1
    }

    fn brick_rows(&self) -> RangeInclusive<i32> {
        self.extent.min_section_y() - 1..=self.max_y()
    }

    fn colours(&self, section: IVec3) -> bool {
        self.columns_from_camera(column_of(section)) <= self.radius
            && self.world_rows().contains(&section.y)
    }

    fn world_rows(&self) -> RangeInclusive<i32> {
        self.extent.min_section_y()..=self.max_y()
    }

    fn around(&self, reach: i32) -> impl Iterator<Item = ColumnPos> + use<> {
        let camera = column_of(self.camera);
        (-reach..=reach).flat_map(move |dz| {
            (-reach..=reach).map(move |dx| ColumnPos::new(camera.x + dx, camera.z + dz))
        })
    }
}

fn column_of(section: IVec3) -> ColumnPos {
    ColumnPos::new(section.x, section.z)
}

fn holds_emitter(stored: &StoredBlocks, registry: &LightRegistry) -> bool {
    stored
        .states
        .iter()
        .any(|&state| !registry.emission(state.into()).is_zero())
        && stored
            .cells
            .iter()
            .any(|&state| !registry.emission(state.into()).is_zero())
}

fn emitter_rows(column: &Column, registry: &LightRegistry) -> Vec<i32> {
    column
        .sections()
        .filter_map(|(y, section)| holds_emitter(section.blocks.as_ref()?, registry).then_some(y))
        .collect()
}

fn row_wanted(
    scope: &Scope,
    column: ColumnPos,
    y: i32,
    store: &ColumnStore,
    emitters: &HashMap<ColumnPos, Vec<i32>>,
) -> bool {
    if !store.holds(column) || scope.columns_from_camera(column) > scope.radius + 1 {
        return false;
    }
    for dz in -2..=2 {
        for dx in -2..=2 {
            let around = ColumnPos::new(column.x + dx, column.z + dz);
            if emitters
                .get(&around)
                .is_some_and(|rows| rows.iter().any(|emitter| (emitter - y).abs() <= 2))
            {
                return true;
            }
        }
    }
    false
}

fn wanted_rows<'a>(
    scope: &Scope,
    column: ColumnPos,
    loaded: impl Fn(ColumnPos) -> bool,
    emitters: impl Fn(ColumnPos) -> Option<&'a [i32]>,
) -> Vec<i32> {
    if !loaded(column) || scope.columns_from_camera(column) > scope.radius + 1 {
        return Vec::new();
    }
    let mut near = Vec::new();
    for dz in -2..=2 {
        for dx in -2..=2 {
            let around = ColumnPos::new(column.x + dx, column.z + dz);
            near.extend(emitters(around).into_iter().flatten().copied());
        }
    }
    scope
        .brick_rows()
        .filter(|y| near.iter().any(|emitter| (emitter - y).abs() <= 2))
        .collect()
}

fn rebuilt_by(at: ColumnPos) -> [ColumnPos; 3] {
    [
        at,
        ColumnPos::new(at.x - 1, at.z),
        ColumnPos::new(at.x, at.z - 1),
    ]
}

fn dirtied_by(at: ColumnPos, extent: ColumnLayout) -> impl Iterator<Item = IVec3> {
    let rows = extent.min_section_y() - 1..=extent.min_section_y() + extent.sections().get() as i32;
    rows.flat_map(move |y| {
        (-1..=1).flat_map(move |dz| (-1..=1).map(move |dx| IVec3::new(at.x + dx, y, at.z + dz)))
    })
}

fn dirtied_section(at: SectionPos, scope: &Scope) -> impl Iterator<Item = IVec3> {
    let low_y = at.y.saturating_sub(1).max(scope.extent.min_section_y());
    let high_y = at.y.saturating_add(1).min(scope.max_y());
    (low_y..=high_y).flat_map(move |y| {
        (-1..=1).flat_map(move |dz| (-1..=1).map(move |dx| IVec3::new(at.x + dx, y, at.z + dz)))
    })
}

fn reset(extent: ColumnLayout) -> VolumeCommand {
    VolumeCommand::Reset {
        min_section_y: extent.min_section_y(),
        sections: extent.sections().get(),
    }
}

impl LightVolumeFeed {
    pub fn idle(&self) -> bool {
        self.to_build.is_empty() && self.building.is_empty() && self.dirty.is_empty()
    }

    fn clear(&mut self) {
        *self = Self::default();
    }

    fn stop(&mut self, queue: &VolumeQueue) {
        if let Some(extent) = self.extent
            && queue.radius() > 0
        {
            queue.push(reset(extent));
        }
        self.clear();
    }

    fn start(
        &mut self,
        generation: u64,
        scope: &Scope,
        store: &ColumnStore,
        rows: impl Fn(&Column) -> Vec<i32>,
        queue: &VolumeQueue,
    ) {
        self.clear();
        self.active = true;
        self.generation = generation;
        self.extent = Some(scope.extent);
        self.camera = column_of(scope.camera);
        queue.push(reset(scope.extent));
        let mut resident: Vec<ColumnPos> = store.resident().map(|(at, _)| at).collect();
        resident.sort_unstable_by_key(|&at| scope.columns_from_camera(at));
        for at in resident {
            if let Some(column) = store.get(at) {
                self.arrive(at, rows(column), scope, |c| store.holds(c));
            }
        }
    }

    fn arrive(
        &mut self,
        at: ColumnPos,
        emitter_rows: Vec<i32>,
        scope: &Scope,
        loaded: impl Fn(ColumnPos) -> bool,
    ) {
        let lit = !emitter_rows.is_empty();
        if lit {
            self.emitters.insert(at, emitter_rows);
        } else {
            self.emitters.remove(&at);
        }
        let stale = rebuilt_by(at);
        for dz in -2..=2 {
            for dx in -2..=2 {
                let column = ColumnPos::new(at.x + dx, at.z + dz);
                let rebuilt = stale.contains(&column);
                if !rebuilt && !lit {
                    continue;
                }
                let rows = wanted_rows(scope, column, &loaded, |around| {
                    self.emitters.get(&around).map(Vec::as_slice)
                });
                for y in rows {
                    let section = IVec3::new(column.x, y, column.z);
                    if rebuilt || !self.built.contains_key(&section) {
                        self.to_build.insert(section);
                    }
                }
            }
        }
        for section in dirtied_by(at, scope.extent) {
            if scope.colours(section) && loaded(column_of(section)) {
                self.dirty.insert(section);
            }
        }
    }

    fn depart(&mut self, at: ColumnPos, scope: &Scope) {
        self.emitters.remove(&at);
        self.to_build.retain(|&section| column_of(section) != at);
        self.building.retain(|&section, _| column_of(section) != at);
        self.dirty.retain(|&section| column_of(section) != at);
        for y in scope.brick_rows() {
            let section = IVec3::new(at.x, y, at.z);
            if self.built.remove(&section).is_some() || scope.colours(section) {
                self.evicting.push(section);
            }
        }
    }

    fn follow(&mut self, scope: &Scope, loaded: impl Fn(ColumnPos) -> bool) {
        let camera = column_of(scope.camera);
        if camera == self.camera {
            return;
        }
        let before = Scope {
            camera: IVec3::new(self.camera.x, 0, self.camera.z),
            ..*scope
        };
        self.camera = camera;
        let reach = scope.radius + 1;
        let beyond = |section: IVec3| scope.columns_from_camera(column_of(section)) > reach;
        let evicting = &mut self.evicting;
        self.built.retain(|&section, _| {
            let keep = !beyond(section);
            if !keep {
                evicting.push(section);
            }
            keep
        });
        self.to_build.retain(|&section| !beyond(section));
        self.building.retain(|&section, _| !beyond(section));
        self.dirty.retain(|&section| scope.colours(section));
        for column in scope.around(reach) {
            if before.columns_from_camera(column) <= reach {
                continue;
            }
            let rows = wanted_rows(scope, column, &loaded, |around| {
                self.emitters.get(&around).map(Vec::as_slice)
            });
            for y in rows {
                let section = IVec3::new(column.x, y, column.z);
                if !self.built.contains_key(&section) {
                    self.to_build.insert(section);
                }
            }
        }
        for column in scope.around(scope.radius) {
            if before.columns_from_camera(column) > scope.radius && loaded(column) {
                self.dirty.extend(
                    scope
                        .world_rows()
                        .map(|y| IVec3::new(column.x, y, column.z)),
                );
            }
        }
    }

    fn recolour(&mut self, scope: &Scope, loaded: impl Fn(ColumnPos) -> bool) {
        self.to_build.extend(self.built.keys().copied());
        self.to_build
            .extend(self.building.drain().map(|(section, _)| section));
        for column in scope.around(scope.radius).filter(|&column| loaded(column)) {
            self.dirty.extend(
                scope
                    .world_rows()
                    .map(|y| IVec3::new(column.x, y, column.z)),
            );
        }
    }

    fn observe(
        &mut self,
        change: &ColumnChange,
        store: &ColumnStore,
        scope: &Scope,
        rows: impl Fn(&Column) -> Vec<i32>,
    ) {
        match change {
            ColumnChange::Arrived(at, _) => {
                if let Some(column) = store.get(*at) {
                    self.arrive(*at, rows(column), scope, |c| store.holds(c));
                }
            }
            ColumnChange::Departed(at, _) => self.depart(*at, scope),
            ColumnChange::Rebiomed(_)
            | ColumnChange::Relit(..)
            | ColumnChange::Filled(_)
            | ColumnChange::Reblocked(..)
            | ColumnChange::Signed(_) => {}
        }
    }

    fn reconcile_column_bricks(
        &mut self,
        target: ColumnPos,
        rebuilt: bool,
        affected_rows: &RangeInclusive<i32>,
        scope: &Scope,
        store: &ColumnStore,
    ) {
        for y in scope.brick_rows() {
            let section = IVec3::new(target.x, y, target.z);
            if row_wanted(scope, target, y, store, &self.emitters) {
                if (rebuilt && affected_rows.contains(&y)) || !self.built.contains_key(&section) {
                    self.to_build.insert(section);
                }
            } else {
                self.to_build.remove(&section);
                self.building.remove(&section);
                if self.built.remove(&section).is_some() {
                    self.evicting.push(section);
                }
            }
        }
    }

    fn reblock(
        &mut self,
        at: SectionPos,
        store: &ColumnStore,
        scope: &Scope,
        has_emitter: impl Fn(&StoredBlocks) -> bool,
    ) {
        let col = ColumnPos::new(at.x, at.z);
        let Some(column) = store.get(col) else {
            return;
        };
        let has = column.stored_blocks(at.y).is_some_and(has_emitter);
        let had = self
            .emitters
            .get(&col)
            .is_some_and(|rows| rows.contains(&at.y));
        let emitters_changed = had != has;
        if emitters_changed {
            if has {
                let entry = self.emitters.entry(col).or_default();
                entry.push(at.y);
                entry.sort_unstable();
            } else if let Some(entry) = self.emitters.get_mut(&col) {
                entry.retain(|&y| y != at.y);
                if entry.is_empty() {
                    self.emitters.remove(&col);
                }
            }
        }
        let brick_rows = scope.brick_rows();
        let affected_rows = at.y.saturating_sub(1).max(*brick_rows.start())
            ..=at.y.saturating_add(1).min(*brick_rows.end());
        let stale = rebuilt_by(col);
        if emitters_changed {
            for dz in -2..=2 {
                for dx in -2..=2 {
                    let target = ColumnPos::new(col.x + dx, col.z + dz);
                    let rebuilt = stale.contains(&target);
                    self.reconcile_column_bricks(target, rebuilt, &affected_rows, scope, store);
                }
            }
        } else {
            for target in stale {
                for y in affected_rows.clone() {
                    if row_wanted(scope, target, y, store, &self.emitters) {
                        self.to_build.insert(IVec3::new(target.x, y, target.z));
                    }
                }
            }
        }
        for section in dirtied_section(at, scope) {
            if scope.colours(section) && store.holds(column_of(section)) {
                self.dirty.insert(section);
            }
        }
    }

    fn land(&mut self, queue: &VolumeQueue) {
        for section in self.evicting.drain(..) {
            queue.push(VolumeCommand::Evict { section });
        }
        let built = &mut self.built;
        self.building
            .retain(|&section, task| match check_ready(task) {
                Some(brick) => {
                    queue.push(VolumeCommand::Brick {
                        section,
                        words: brick.words,
                    });
                    built.insert(section, brick.emitters);
                    false
                }
                None => true,
            });
    }

    fn admit(
        &mut self,
        scope: &Scope,
        store: &ColumnStore,
        registry: &Arc<LightRegistry>,
        colours: &LightColors,
        per_frame: usize,
    ) {
        let mut next: Vec<IVec3> = self
            .to_build
            .iter()
            .copied()
            .filter(|section| !self.building.contains_key(section))
            .collect();
        next.sort_unstable_by_key(|&section| (section - scope.camera).length_squared());
        next.truncate(per_frame);
        let bounds = LightBounds::new(scope.extent.min_section_y(), scope.max_y());
        let pool = AsyncComputeTaskPool::get();
        for section in next {
            self.to_build.remove(&section);
            let column = column_of(section);
            if !store.holds(column) {
                continue;
            }
            let world = store.around(column);
            let (registry, colours) = (registry.clone(), colours.clone());
            let task = pool.spawn(async move {
                let at = SectionPos(section);
                pack(&section_bricks(at, bounds, &registry, &colours, &world))
            });
            self.building.insert(section, task);
        }
    }

    fn take_ready(&mut self) -> Vec<IVec3> {
        let pending = self.to_build.len() + self.building.len();
        let ready: Vec<IVec3> = if pending == 0 {
            self.dirty.iter().copied().collect()
        } else if pending * 27 < self.dirty.len() {
            let blocked: HashSet<IVec3> = self
                .to_build
                .iter()
                .chain(self.building.keys())
                .flat_map(|&section| neighbours(SectionPos(section)).map(|n| n.0))
                .collect();
            self.dirty
                .iter()
                .copied()
                .filter(|section| !blocked.contains(section))
                .collect()
        } else {
            self.dirty
                .iter()
                .copied()
                .filter(|&section| {
                    neighbours(SectionPos(section))
                        .all(|n| !self.to_build.contains(&n.0) && !self.building.contains_key(&n.0))
                })
                .collect()
        };
        for section in &ready {
            self.dirty.remove(section);
        }
        ready
    }

    fn push_dirty(&mut self, colours: &LightColors, queue: &VolumeQueue) {
        for section in self.take_ready() {
            let types = reaching_types(SectionPos(section), |n| {
                self.built.get(&n.0).map(Vec::as_slice)
            });
            queue.push(VolumeCommand::Dirty {
                section,
                lanes: lanes(&types, colours),
            });
        }
    }
}

fn feed_light_volume(
    mut feed: ResMut<LightVolumeFeed>,
    mut changes: MessageReader<ColumnChange>,
    store: Res<ColumnStore>,
    queue: Res<VolumeQueue>,
    origin: Res<CameraOrigin>,
    colours: Option<Res<LightColors>>,
    blocks: Option<Res<Blocks>>,
    bricks: Res<BricksPerFrame>,
) {
    let radius = queue.radius();
    let (Some(colours), Some(blocks), Some(extent), 1..) =
        (colours, blocks, store.extent(), radius)
    else {
        if feed.active {
            feed.stop(&queue);
        }
        return;
    };
    let feed = &mut *feed;
    let registry = block_light_registry(&blocks);
    let rows = |column: &Column| emitter_rows(column, &registry);
    let scope = Scope {
        camera: origin.section,
        radius: i32::from(radius),
        extent,
    };
    let generation = queue.generation();
    if !feed.active || feed.generation != generation || feed.extent != Some(extent) {
        changes.clear();
        feed.start(generation, &scope, &store, rows, &queue);
    } else {
        let mut reblocked = HashSet::new();
        for change in changes.read() {
            if let ColumnChange::Reblocked(at, _) = change {
                reblocked.insert(SectionPos::from(*at));
            }
            feed.observe(change, &store, &scope, rows);
        }
        let section_lit = |stored: &StoredBlocks| holds_emitter(stored, &registry);
        for at in reblocked {
            feed.reblock(at, &store, &scope, section_lit);
        }
        feed.follow(&scope, |c| store.holds(c));
        if colours.is_changed() {
            feed.recolour(&scope, |c| store.holds(c));
        }
    }
    feed.land(&queue);
    feed.admit(&scope, &store, &registry, &colours, bricks.0);
    feed.push_dirty(&colours, &queue);
}

fn unsettled(feed: Res<LightVolumeFeed>, queue: Res<VolumeQueue>) -> bool {
    !(feed.idle() && queue.idle())
}

fn report_unsettled(mut unsettled: MessageWriter<Unsettled>) {
    unsettled.write(Unsettled);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_client_column::{AIR, Dimension, Section};
    use mcrs_minecraft_client_session_fixtures::air_section;
    use mcrs_minecraft_light_color::colors::LightType;
    use mcrs_voxel::BlockStateId;
    use std::time::Duration;

    const EXTENT: ColumnLayout = ColumnLayout::new(0, 4).expect("a column extent");

    fn scope(radius: i32) -> Scope {
        Scope {
            camera: IVec3::ZERO,
            radius,
            extent: EXTENT,
        }
    }

    fn columns(sections: &HashSet<IVec3>) -> HashSet<ColumnPos> {
        sections.iter().map(|&section| column_of(section)).collect()
    }

    fn square(reach: i32) -> impl Iterator<Item = ColumnPos> {
        (-reach..=reach).flat_map(move |dz| (-reach..=reach).map(move |dx| ColumnPos::new(dx, dz)))
    }

    #[test]
    fn an_arrival_rebuilds_its_own_and_its_west_and_north_neighbours_bricks() {
        let scope = scope(6);
        let mut feed = LightVolumeFeed::default();
        for column in square(4) {
            feed.emitters.insert(column, vec![1]);
            for y in scope.brick_rows() {
                feed.built
                    .insert(IVec3::new(column.x, y, column.z), Vec::new());
            }
        }
        let at = ColumnPos::new(1, 1);
        feed.arrive(at, vec![1], &scope, |_| true);
        let rebuilt = [at, ColumnPos::new(0, 1), ColumnPos::new(1, 0)];
        assert_eq!(columns(&feed.to_build), HashSet::from(rebuilt));
        for column in rebuilt {
            let rows = feed
                .to_build
                .iter()
                .filter(|&&section| column_of(section) == column)
                .count();
            assert_eq!(rows, scope.brick_rows().count(), "{column:?}");
        }
    }

    #[test]
    fn an_arrival_builds_the_bricks_its_emitters_bring_into_reach() {
        let scope = scope(6);
        let mut feed = LightVolumeFeed::default();
        feed.arrive(ColumnPos::new(0, 0), vec![2], &scope, |_| true);
        assert_eq!(columns(&feed.to_build), square(2).collect());
        let rows: HashSet<i32> = feed.to_build.iter().map(|section| section.y).collect();
        assert_eq!(rows, HashSet::from([0, 1, 2, 3]));
    }

    #[test]
    fn an_arrival_dirties_every_section_within_one_of_its_own() {
        let scope = scope(8);
        let mut feed = LightVolumeFeed::default();
        let at = ColumnPos::new(-3, 5);
        let missing = ColumnPos::new(-2, 6);
        feed.arrive(at, Vec::new(), &scope, |column| column != missing);
        let expected: HashSet<IVec3> = square(1)
            .map(|d| ColumnPos::new(at.x + d.x, at.z + d.z))
            .filter(|&column| column != missing)
            .flat_map(|column| (0..4).map(move |y| IVec3::new(column.x, y, column.z)))
            .collect();
        assert_eq!(feed.dirty, expected);

        let mut feed = LightVolumeFeed::default();
        feed.arrive(ColumnPos::new(8, 0), Vec::new(), &scope, |_| true);
        assert!(feed.dirty.iter().all(|section| section.x <= 8));
        assert_eq!(feed.dirty.len(), 2 * 3 * 4);
    }

    #[test]
    fn a_block_change_builds_the_bricks_of_its_column_again_and_colours_around_it() {
        let scope = scope(4);
        let mut store = ColumnStore::default();
        store.enter(EXTENT);
        let at = ColumnPos::new(0, 0);
        store.insert(at, column(&[2]));
        let mut feed = LightVolumeFeed::default();
        feed.arrive(at, vec![2], &scope, |column| store.holds(column));
        feed.built
            .extend(feed.to_build.drain().map(|section| (section, Vec::new())));
        feed.dirty.clear();

        let lamp = glowstone();
        feed.reblock(SectionPos::new(0, 2, 0), &store, &scope, |stored| {
            stored.cells.contains(&lamp)
        });
        assert!(
            (1..=3).all(|y| feed.to_build.contains(&IVec3::new(at.x, y, at.z))),
            "{:?}",
            feed.to_build
        );
        assert!(!feed.to_build.contains(&IVec3::new(at.x, 0, at.z)));
        assert!(!feed.to_build.contains(&IVec3::new(at.x, -1, at.z)));
        assert!(feed.dirty.contains(&IVec3::new(at.x, 2, at.z)));
        assert!(!feed.dirty.contains(&IVec3::new(at.x, 0, at.z)));
    }

    #[test]
    fn a_block_change_in_a_tall_column_leaves_distant_rows_untouched() {
        let extent = ColumnLayout::new(0, 16).expect("a column extent");
        let scope = Scope {
            camera: IVec3::ZERO,
            radius: 4,
            extent,
        };
        let mut store = ColumnStore::default();
        store.enter(extent);
        let at = ColumnPos::new(0, 0);
        store.insert(at, column_in(extent, &[0, 10]));
        let mut feed = LightVolumeFeed::default();
        feed.arrive(at, vec![0, 10], &scope, |column| store.holds(column));
        feed.built
            .extend(feed.to_build.drain().map(|section| (section, Vec::new())));
        feed.dirty.clear();

        let lamp = glowstone();
        feed.reblock(SectionPos::new(0, 10, 0), &store, &scope, |stored| {
            stored.cells.contains(&lamp)
        });
        assert_eq!(
            feed.to_build,
            HashSet::from([
                IVec3::new(0, 9, 0),
                IVec3::new(0, 10, 0),
                IVec3::new(0, 11, 0),
            ])
        );
        assert!(feed.dirty.iter().all(|s| (9..=11).contains(&s.y)));
        assert!(feed.dirty.contains(&IVec3::new(0, 10, 0)));
    }

    #[test]
    fn a_light_update_changes_nothing() {
        let scope = scope(4);
        let mut store = ColumnStore::default();
        store.enter(EXTENT);
        let at = ColumnPos::new(0, 0);
        store.insert(at, Column::unlit(0, vec![air_section(0); 4]));
        let mut feed = LightVolumeFeed::default();
        feed.arrive(at, vec![2], &scope, |column| store.holds(column));
        let before = (
            feed.emitters.clone(),
            feed.to_build.clone(),
            feed.dirty.clone(),
        );
        let change = ColumnChange::Relit(at, vec![0, 1]);
        feed.observe(&change, &store, &scope, |_: &Column| -> Vec<i32> {
            panic!("a light update reads no column")
        });
        assert_eq!((feed.emitters, feed.to_build, feed.dirty), before);
    }

    #[test]
    fn an_empty_section_of_a_loaded_column_is_air_and_a_missing_column_is_unloaded() {
        use mcrs_minecraft_volume::{BlockVolume, SectionBlocks, Unavailable};

        fn check(source: &impl BlockVolume, stone: BlockStateId) {
            let air = source
                .section(SectionPos::new(2, 0, -1))
                .expect("a loaded column");
            assert_eq!(air.uniform(), Some(AIR));
            let blocks = source
                .section(SectionPos::new(2, 1, -1))
                .expect("a loaded column");
            assert_eq!(blocks.uniform(), Some(stone));
            assert_eq!(
                source.section(SectionPos::new(3, 0, -1)).err(),
                Some(Unavailable::Unloaded)
            );
        }

        let stone_state = BlockStateId::checked(1, 2).expect("a state past air");
        let mut store = ColumnStore::default();
        store.enter(EXTENT);
        let stone = StoredBlocks::filled(stone_state);
        let sections = [None, Some(stone), None, None].map(|blocks| Section {
            blocks,
            ..air_section(0)
        });
        let at = ColumnPos::new(2, -1);
        store.insert(at, Column::unlit(0, sections.into()));
        check(&store, stone_state);
        check(&store.around(at), stone_state);
    }

    #[test]
    fn bricks_are_wanted_only_near_emitters_and_one_column_past_the_radius() {
        let scope = scope(2);
        let emitters: HashMap<ColumnPos, Vec<i32>> =
            HashMap::from([(ColumnPos::new(2, 0), vec![3])]);
        let rows = |x, z, loaded| {
            wanted_rows(
                &scope,
                ColumnPos::new(x, z),
                |_| loaded,
                |column| emitters.get(&column).map(Vec::as_slice),
            )
        };
        assert_eq!(rows(2, 0, true), [1, 2, 3]);
        assert_eq!(rows(0, 2, true), [1, 2, 3]);
        assert_eq!(rows(3, 0, true), [1, 2, 3], "one column past the radius");
        assert!(rows(4, 0, true).is_empty(), "two columns past the radius");
        assert!(
            rows(-1, 0, true).is_empty(),
            "three columns from the emitter"
        );
        assert!(rows(2, 0, false).is_empty(), "an unloaded column");

        let emitters: HashMap<ColumnPos, Vec<i32>> =
            HashMap::from([(ColumnPos::new(0, 0), vec![0])]);
        let below = wanted_rows(
            &scope,
            ColumnPos::new(0, 0),
            |_| true,
            |column| emitters.get(&column).map(Vec::as_slice),
        );
        assert_eq!(below, [-1, 0, 1, 2], "the section below the world is built");
    }

    #[test]
    fn a_section_is_dirtied_only_once_its_neighbours_bricks_are_built() {
        let mut feed = LightVolumeFeed::default();
        let section = IVec3::new(4, 1, -2);
        feed.dirty.insert(section);
        feed.to_build.insert(section + IVec3::new(1, 1, -1));
        assert!(feed.take_ready().is_empty());
        assert!(feed.dirty.contains(&section));
        feed.to_build.clear();
        feed.to_build.insert(section + IVec3::new(2, 0, 0));
        assert_eq!(feed.take_ready(), [section]);
        assert!(feed.dirty.is_empty());

        feed.to_build = HashSet::from([IVec3::ZERO]);
        feed.dirty = (0..60).map(|x| IVec3::new(x, 0, 0)).collect();
        let mut ready = feed.take_ready();
        ready.sort_by_key(|section| section.x);
        let expected: Vec<IVec3> = (2..60).map(|x| IVec3::new(x, 0, 0)).collect();
        assert_eq!(ready, expected);
        assert_eq!(feed.dirty, HashSet::from([IVec3::ZERO, IVec3::X]));
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    enum Sent {
        Reset(i32, u32),
        Brick(IVec3),
        Evict(IVec3),
        Dirty(IVec3),
    }

    fn sent(command: &VolumeCommand) -> Sent {
        match command {
            VolumeCommand::Reset {
                min_section_y,
                sections,
            } => Sent::Reset(*min_section_y, *sections),
            VolumeCommand::Brick { section, .. } => Sent::Brick(*section),
            VolumeCommand::Evict { section } => Sent::Evict(*section),
            VolumeCommand::Dirty { section, .. } => Sent::Dirty(*section),
        }
    }

    fn publish_changes(
        mut store: ResMut<ColumnStore>,
        mut changes: MessageWriter<ColumnChange>,
        mut drained: Local<Vec<ColumnChange>>,
    ) {
        store.bypass_change_detection().drain_changes(&mut drained);
        changes.write_batch(drained.drain(..));
    }

    fn glowstone() -> BlockStateId {
        mcrs_minecraft_registry_fixtures::test_corpus()
            .0
            .0
            .default_state("minecraft:glowstone")
            .unwrap()
    }

    fn light_colours(rgb: [u8; 3]) -> LightColors {
        let lamp = glowstone().index();
        let mut types = vec![LightType::DEFAULT; lamp + 1];
        types[lamp] = LightType(1);
        LightColors::new(vec![rgb], types)
    }

    fn column_in(extent: ColumnLayout, lit: &[i32]) -> Column {
        let lamp = glowstone();
        let sections =
            extent.min_section_y()..extent.min_section_y() + extent.sections().get() as i32;
        let sections = sections
            .map(|y| Section {
                blocks: lit.contains(&y).then(|| {
                    let mut blocks = StoredBlocks::filled(AIR);
                    blocks.cells[0] = lamp;
                    blocks.states.push(lamp);
                    blocks
                }),
                ..air_section(0)
            })
            .collect();
        Column::unlit(extent.min_section_y(), sections)
    }

    fn column(lit: &[i32]) -> Column {
        column_in(EXTENT, lit)
    }

    fn app(radius: u8) -> App {
        let mut store = ColumnStore::default();
        store.enter(EXTENT);
        let queue = VolumeQueue::default();
        queue.restart(radius);
        let mut app = App::new();
        app.add_plugins(bevy::app::TaskPoolPlugin::default())
            .add_message::<ColumnChange>()
            .insert_resource(store)
            .insert_resource(queue)
            .insert_resource(mcrs_minecraft_registry_fixtures::test_corpus().0.clone())
            .insert_resource(light_colours([255, 64, 0]))
            .insert_resource(BricksPerFrame(
                LightVolumePlugin::default().bricks_per_frame,
            ))
            .init_resource::<CameraOrigin>()
            .init_resource::<LightVolumeFeed>()
            .add_systems(
                Update,
                (publish_changes, feed_light_volume)
                    .chain()
                    .run_if(resource_exists::<ColumnStore>),
            );
        app
    }

    fn store(app: &mut App) -> Mut<'_, ColumnStore> {
        app.world_mut().resource_mut::<ColumnStore>()
    }

    fn settle_commands(app: &mut App) -> Vec<VolumeCommand> {
        let queue = app.world().resource::<VolumeQueue>().clone();
        let mut commands = Vec::new();
        for _ in 0..5000 {
            app.update();
            queue.take(&mut commands);
            let feed = app.world().resource::<LightVolumeFeed>();
            if feed.idle() {
                return commands;
            }
            if !feed.building.is_empty() {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        panic!("the feeder did not settle");
    }

    fn settle(app: &mut App) -> Vec<Sent> {
        settle_commands(app).iter().map(sent).collect()
    }

    fn picked(sent: &[Sent], pick: impl Fn(Sent) -> Option<IVec3>) -> HashSet<IVec3> {
        sent.iter().filter_map(|&command| pick(command)).collect()
    }

    fn bricks(sent: &[Sent]) -> HashSet<IVec3> {
        picked(sent, |command| match command {
            Sent::Brick(section) => Some(section),
            _ => None,
        })
    }

    fn evicted(sent: &[Sent]) -> HashSet<IVec3> {
        picked(sent, |command| match command {
            Sent::Evict(section) => Some(section),
            _ => None,
        })
    }

    fn dirtied(sent: &[Sent]) -> HashSet<IVec3> {
        picked(sent, |command| match command {
            Sent::Dirty(section) => Some(section),
            _ => None,
        })
    }

    fn rows_of(columns: &[ColumnPos], rows: RangeInclusive<i32>) -> HashSet<IVec3> {
        columns
            .iter()
            .flat_map(|column| rows.clone().map(|y| IVec3::new(column.x, y, column.z)))
            .collect()
    }

    fn row(xs: RangeInclusive<i32>) -> Vec<ColumnPos> {
        xs.map(|x| ColumnPos::new(x, 0)).collect()
    }

    #[test]
    fn removing_the_last_emitter_evicts_orphaned_bricks_and_dirties_neighbours() {
        let mut app = app(2);
        let at = ColumnPos::new(0, 0);
        let neighbour = ColumnPos::new(1, 0);
        store(&mut app).insert(at, column(&[2]));
        store(&mut app).insert(neighbour, column(&[]));
        let initial = settle(&mut app);
        assert!(bricks(&initial).contains(&IVec3::new(0, 2, 0)));
        assert!(bricks(&initial).contains(&IVec3::new(1, 2, 0)));

        store(&mut app).set_block(mcrs_voxel::BlockPos::new(0, 32, 0), AIR);
        let commands = settle_commands(&mut app);
        let sent_after: Vec<Sent> = commands.iter().map(sent).collect();
        let gone = evicted(&sent_after);
        assert!(gone.contains(&IVec3::new(0, 2, 0)), "{gone:?}");
        assert!(gone.contains(&IVec3::new(1, 2, 0)), "{gone:?}");
        let feed = app.world().resource::<LightVolumeFeed>();
        assert!(!feed.emitters.contains_key(&at));
        assert!(!feed.built.contains_key(&IVec3::new(0, 2, 0)));
        assert!(!feed.built.contains_key(&IVec3::new(1, 2, 0)));
        for target in [IVec3::new(0, 2, 0), IVec3::new(1, 2, 0)] {
            let dirty = commands.iter().find_map(|command| match command {
                VolumeCommand::Dirty { section, lanes } if *section == target => Some(lanes),
                _ => None,
            });
            assert_eq!(dirty.map(Vec::as_slice), Some(&[][..]), "{target:?}");
        }

        app.world().resource::<VolumeQueue>().restart(3);
        let restarted = settle(&mut app);
        assert!(
            bricks(&restarted).is_empty(),
            "removed emitter must not resurrect after restart: {:?}",
            bricks(&restarted)
        );

        store(&mut app).set_block(mcrs_voxel::BlockPos::new(0, 32, 0), glowstone());
        let relit = settle(&mut app);
        assert!(bricks(&relit).contains(&IVec3::new(0, 2, 0)));
        assert!(bricks(&relit).contains(&IVec3::new(1, 2, 0)));
    }

    #[test]
    fn the_feeder_follows_columns_the_camera_and_the_colours() {
        a_departed_column_evicts_every_brick_it_built();
        moving_the_camera_evicts_what_leaves_and_builds_what_enters_the_radius();
        switching_off_and_on_resets_and_rescans_without_replaying_old_changes();
        a_disconnect_resets_the_volume_and_a_rejoin_builds_it_again();
        a_new_extent_resets_the_volume();
        reloaded_colours_rebuild_and_recolour_the_radius();
    }

    fn a_departed_column_evicts_every_brick_it_built() {
        let mut app = app(2);
        let (lit, plain) = (ColumnPos::new(1, 0), ColumnPos::new(0, 0));
        store(&mut app).insert(lit, column(&[1]));
        store(&mut app).insert(plain, column(&[]));
        let joined = settle(&mut app);
        assert_eq!(joined[0], Sent::Reset(0, 4));
        let own = rows_of(&[lit], -1..=3);
        let neighbour = rows_of(&[plain], -1..=3);
        assert_eq!(bricks(&joined), &own | &neighbour);

        store(&mut app).remove(lit);
        let left = settle(&mut app);
        let expected: HashSet<Sent> = own.iter().map(|&section| Sent::Evict(section)).collect();
        assert_eq!(left.iter().copied().collect::<HashSet<_>>(), expected);
        assert_eq!(left.len(), expected.len(), "each brick is evicted once");
        let feed = app.world().resource::<LightVolumeFeed>();
        assert!(!feed.emitters.contains_key(&lit));
        assert_eq!(
            feed.built.keys().copied().collect::<HashSet<_>>(),
            neighbour,
            "the neighbour keeps the bricks the departed light reached"
        );
    }

    fn moving_the_camera_evicts_what_leaves_and_builds_what_enters_the_radius() {
        let mut app = app(1);
        for column in row(-1..=5) {
            store(&mut app).insert(column, column_lit());
        }
        let joined = settle(&mut app);
        assert_eq!(bricks(&joined), rows_of(&row(-1..=2), -1..=3));
        assert_eq!(dirtied(&joined), rows_of(&row(-1..=1), 0..=3));

        app.world_mut()
            .resource_mut::<CameraOrigin>()
            .map_unchanged(|origin| &mut origin.section)
            .set_if_neq(IVec3::new(3, 1, 0));
        let moved = settle(&mut app);
        assert!(
            !moved
                .iter()
                .any(|command| matches!(command, Sent::Reset(..)))
        );
        assert_eq!(evicted(&moved), rows_of(&row(-1..=0), -1..=3));
        assert_eq!(bricks(&moved), rows_of(&row(3..=5), -1..=3));
        assert_eq!(dirtied(&moved), rows_of(&row(2..=4), 0..=3));
        let evicts = moved
            .iter()
            .filter(|command| matches!(command, Sent::Evict(_)))
            .count();
        assert_eq!(evicts, 10, "each brick is evicted once");
    }

    fn column_lit() -> Column {
        column(&[1])
    }

    fn switching_off_and_on_resets_and_rescans_without_replaying_old_changes() {
        let mut app = app(1);
        let (kept, gone, new) = (
            ColumnPos::new(0, 0),
            ColumnPos::new(1, 0),
            ColumnPos::new(-1, 0),
        );
        store(&mut app).insert(kept, column_lit());
        store(&mut app).insert(gone, column_lit());
        settle(&mut app);

        let queue = app.world().resource::<VolumeQueue>().clone();
        queue.close();
        app.update();
        let feed = app.world().resource::<LightVolumeFeed>();
        assert!(!feed.active && feed.built.is_empty() && feed.emitters.is_empty());

        store(&mut app).insert(kept, column_lit());
        store(&mut app).remove(gone);
        app.update();
        let mut commands = Vec::new();
        queue.take(&mut commands);
        assert!(
            commands.is_empty(),
            "nothing is sent while the volume is closed"
        );

        store(&mut app).insert(new, column_lit());
        queue.restart(1);
        let back = settle(&mut app);
        assert_eq!(back[0], Sent::Reset(0, 4));
        assert_eq!(
            back.iter()
                .filter(|command| matches!(command, Sent::Reset(..)))
                .count(),
            1
        );
        assert!(evicted(&back).is_empty(), "the departure is not replayed");
        let built: Vec<Sent> = back
            .iter()
            .copied()
            .filter(|command| matches!(command, Sent::Brick(_)))
            .collect();
        assert_eq!(bricks(&back), rows_of(&[kept, new], -1..=3));
        assert_eq!(built.len(), bricks(&back).len(), "each brick is built once");
    }

    fn a_disconnect_resets_the_volume_and_a_rejoin_builds_it_again() {
        let mut app = app(1);
        let at = ColumnPos::new(0, 0);
        store(&mut app).insert(at, column_lit());
        assert_eq!(bricks(&settle(&mut app)), rows_of(&[at], -1..=3));

        store(&mut app).clear();
        assert_eq!(settle(&mut app), [Sent::Reset(0, 4)]);
        assert_eq!(settle(&mut app), [], "one disconnect resets once");

        store(&mut app).enter(EXTENT);
        store(&mut app).insert(at, column_lit());
        let back = settle(&mut app);
        assert_eq!(back[0], Sent::Reset(0, 4));
        assert_eq!(bricks(&back), rows_of(&[at], -1..=3));
    }

    fn a_new_extent_resets_the_volume() {
        let mut app = app(1);
        let (lit, plain) = (ColumnPos::new(0, 0), ColumnPos::new(1, 0));
        store(&mut app).insert(lit, column_lit());
        store(&mut app).insert(plain, column(&[]));
        settle(&mut app);

        store(&mut app).enter(Dimension {
            name: "minecraft:the_nether".into(),
            extent: EXTENT,
            sky_light: false,
        });
        store(&mut app).insert(lit, column(&[]));
        let same = settle(&mut app);
        assert!(
            !same
                .iter()
                .any(|command| matches!(command, Sent::Reset(..)))
        );
        assert_eq!(evicted(&same), rows_of(&[lit, plain], -1..=3));
        assert!(bricks(&same).is_empty());
        assert_eq!(dirtied(&same), rows_of(&[lit], 0..=3));

        let tall = ColumnLayout::new(-2, 6).expect("a column extent");
        store(&mut app).enter(Dimension {
            name: "minecraft:overworld".into(),
            extent: tall,
            sky_light: true,
        });
        store(&mut app).insert(lit, column_in(tall, &[1]));
        let taller = settle(&mut app);
        assert_eq!(taller[0], Sent::Reset(-2, 6));
        assert!(
            evicted(&taller).is_empty(),
            "the reset already forgot every section"
        );
        assert_eq!(bricks(&taller), rows_of(&[lit], -1..=3));
        assert_eq!(dirtied(&taller), rows_of(&[lit], -2..=3));
    }

    fn reloaded_colours_rebuild_and_recolour_the_radius() {
        let mut app = app(1);
        store(&mut app).insert(ColumnPos::new(0, 0), column_lit());
        store(&mut app).insert(ColumnPos::new(1, 0), column(&[]));
        store(&mut app).insert(ColumnPos::new(3, 0), column_lit());
        let joined = settle(&mut app);

        let blue = [0, 128, 255];
        app.world_mut().insert_resource(light_colours(blue));
        let commands = settle_commands(&mut app);
        let reloaded: Vec<Sent> = commands.iter().map(sent).collect();
        assert!(
            !reloaded
                .iter()
                .any(|command| matches!(command, Sent::Reset(..) | Sent::Evict(_)))
        );
        assert_eq!(bricks(&reloaded), bricks(&joined));
        assert_eq!(dirtied(&reloaded), dirtied(&joined));
        assert_eq!(
            dirtied(&reloaded),
            rows_of(&[ColumnPos::new(0, 0), ColumnPos::new(1, 0)], 0..=3)
        );
        for command in &commands {
            if let VolumeCommand::Dirty { lanes, .. } = command {
                for lane in lanes.iter().filter(|lane| lane.light_type == LightType(1)) {
                    assert_eq!(lane.colour, Some(blue));
                }
            }
        }
        assert!(
            commands.iter().any(
                |command| matches!(command, VolumeCommand::Dirty { lanes, .. } if !lanes.is_empty())
            ),
            "some section is coloured by the lamp"
        );
    }
}
