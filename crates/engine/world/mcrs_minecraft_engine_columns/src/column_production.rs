use std::mem;
use std::vec;

use bevy_ecs::prelude::Resource;
use mcrs_engine_store::ChunkVersion;
use mcrs_minecraft_chunk::ChunkBlocks;
use mcrs_minecraft_engine_block_update::BlockChange;
use mcrs_minecraft_engine_column_lifecycle::{ColumnLoading, LightGated};
use mcrs_minecraft_engine_dimension::DimensionTypeConfig;
use mcrs_minecraft_engine_section::ColumnIndex;
use mcrs_minecraft_engine_session::ChunkTrackingView;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, SectionPos};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::column_light::ColumnLight;
use crate::column_snapshot::ColumnSnapshots;
use crate::column_store::{ColumnStoreLink, Delivery, NoColumn};
use mcrs_minecraft_anvil::StoredColumn;

#[derive(Resource, Default)]
pub struct ColumnProduction {
    wanted: FxHashMap<ColumnPos, Wanted>,
    due: Vec<ColumnPos>,
    fetching: FxHashMap<ColumnPos, FetchFrom>,
    lit_world: FxHashSet<ColumnPos>,
    light_edits: Vec<ColdLightEdit>,
    light_awaits: Vec<ColumnPos>,
    lit: Vec<ColumnLight>,
    views: Vec<ChunkTrackingView>,
    dropped: Vec<ColumnPos>,
    failed: FxHashSet<ColumnPos>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lights {
    Yes,
    No,
}

impl Lights {
    pub(crate) fn behind(gate: Option<&LightGated>) -> Self {
        gate.map_or(Self::No, |_| Self::Yes)
    }
}

impl ColumnProduction {
    pub fn take_light_edits(&mut self) -> vec::Drain<'_, ColdLightEdit> {
        self.light_edits.drain(..)
    }

    pub fn take_light_awaits(&mut self) -> vec::Drain<'_, ColumnPos> {
        self.light_awaits.drain(..)
    }

    #[must_use]
    pub fn has_light_work(&self) -> bool {
        !self.light_edits.is_empty() || !self.light_awaits.is_empty()
    }

    pub fn lit(&mut self, light: ColumnLight) {
        self.lit.push(light);
    }

    pub fn is_idle(&self) -> bool {
        self.wanted.is_empty()
            && self.fetching.is_empty()
            && self.lit_world.is_empty()
            && self.light_edits.is_empty()
            && self.light_awaits.is_empty()
            && self.lit.is_empty()
    }

    pub(crate) fn has_due_work(&self) -> bool {
        !self.due.is_empty() || !self.fetching.is_empty() || !self.lit.is_empty()
    }

    pub(crate) fn recheck_loaded(&mut self, column: ColumnPos) {
        if self.failed.contains(&column) {
            self.recheck_ring(column);
        }
    }

    pub(crate) fn recheck_ring(&mut self, column: ColumnPos) {
        self.due.extend(column.square(1));
    }

    #[must_use]
    pub fn pending_columns(&self) -> usize {
        self.wanted.len()
    }

    #[must_use]
    pub fn failed_columns(&self) -> usize {
        self.failed.len()
    }

    pub(crate) fn views_match(&self, views: impl Iterator<Item = ChunkTrackingView>) -> bool {
        self.views.iter().copied().eq(views)
    }

    #[must_use]
    pub fn want(&mut self, column: ColumnPos, store: &ColumnStoreLink) -> bool {
        if !self.is_reached(column, 0) {
            return false;
        }
        self.failed.remove(&column);
        self.due.push(column);
        self.wanted
            .entry(column)
            .or_insert_with(|| Wanted::new(Delivery::Version, store.last_written(column)))
            .delivery = Delivery::Version;
        true
    }

    fn relight(&mut self, column: ColumnPos, store: &ColumnStoreLink) {
        if !self.is_reached(column, 0) {
            return;
        }
        self.due.push(column);
        self.wanted
            .entry(column)
            .or_insert_with(|| Wanted::new(Delivery::Light, store.last_written(column)));
    }

    fn fetch(
        &mut self,
        column: ColumnPos,
        loading: Option<&ColumnLoading>,
        store: &mut ColumnStoreLink,
    ) {
        if self.fetching.contains_key(&column) {
            return;
        }
        let loaded = is_loaded(loading, column);
        if store.is_refused(column) || (self.failed.contains(&column) && !loaded) {
            self.drop_wanted(column, store);
            return;
        }
        let from = if loaded {
            FetchFrom::Dimension
        } else {
            store.fetch(column);
            FetchFrom::Store
        };
        self.fetching.insert(column, from);
    }

    fn drop_wanted(&mut self, column: ColumnPos, store: &mut ColumnStoreLink) {
        if self.wanted.remove(&column).is_some() {
            self.dropped.push(column);
            store.check_written(column);
        }
    }

    pub(crate) fn take_dropped(&mut self) -> vec::Drain<'_, ColumnPos> {
        self.dropped.drain(..)
    }

    fn arrive(&mut self, column: ColumnPos, stored: StoredColumn, source: Source, lights: Lights) {
        self.fetching.remove(&column);
        self.recheck_ring(column);
        if lights == Lights::Yes && self.is_viewed(column) {
            for (y, section) in (stored.min_section_y..).zip(&stored.sections) {
                self.light_edits.push(ColdLightEdit::Load {
                    pos: SectionPos::new(column.x, y, column.z),
                    blocks: section.blocks.clone(),
                });
            }
            self.lit_world.insert(column);
        }
        if let Some(wanted) = self.wanted.get_mut(&column)
            && wanted.content.is_none()
        {
            wanted.content = Some(Content { stored, source });
        }
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn wants(&self, column: ColumnPos) -> bool {
        self.wanted.contains_key(&column)
    }

    pub(crate) fn holds(&self, column: ColumnPos) -> bool {
        self.wanted.contains_key(&column) || self.fetching.contains_key(&column)
    }

    pub(crate) fn reads_store(&self, column: ColumnPos) -> bool {
        self.fetching.get(&column) == Some(&FetchFrom::Store)
    }

    pub(crate) fn stop_fetching(&mut self, column: ColumnPos) {
        if self.reads_store(column) {
            self.fetching.remove(&column);
        }
    }

    pub(crate) fn is_viewed(&self, column: ColumnPos) -> bool {
        self.is_reached(column, 1)
    }

    fn is_reached(&self, column: ColumnPos, slack: i32) -> bool {
        self.views.iter().any(|view| view.reaches(column, slack))
    }

    pub(crate) fn screen(
        &mut self,
        views: &mut Vec<ChunkTrackingView>,
        rows: Option<&DimensionTypeConfig>,
        store: &mut ColumnStoreLink,
    ) {
        if *views == self.views {
            views.clear();
            return;
        }
        mem::swap(&mut self.views, views);
        check_left_columns(views, &self.views, store);
        views.clear();
        let views = &self.views;
        self.wanted.retain(|column, _| {
            let kept = views.iter().any(|view| view.reaches(*column, 0));
            if !kept {
                store.check_written(*column);
            }
            kept
        });
        self.failed
            .retain(|column| views.iter().any(|view| view.reaches(*column, 1)));
        let Some(rows) = rows else {
            return;
        };
        let first = rows.min_y >> SectionPos::BITS;
        let count = i32::try_from(rows.section_count).unwrap_or(0);
        let light_edits = &mut self.light_edits;
        self.lit_world.retain(|column| {
            if views.iter().any(|view| view.reaches(*column, 1)) {
                return true;
            }
            for y in first..first.saturating_add(count) {
                light_edits.push(ColdLightEdit::Unload {
                    pos: SectionPos::new(column.x, y, column.z),
                });
            }
            false
        });
    }

    fn finish(
        &mut self,
        column: ColumnPos,
        light: Option<ColumnLight>,
        loading: Option<&ColumnLoading>,
        store: &mut ColumnStoreLink,
    ) {
        let Some(wanted) = self.wanted.get_mut(&column) else {
            return;
        };
        let Some(content) = &wanted.content else {
            return;
        };
        let loaded = is_loaded(loading, column);
        let stale = wanted.changed == Changed::Yes
            || store.last_written(column) != wanted.written
            || (loaded && content.source != Source::Dimension);
        if stale {
            wanted.content = None;
            wanted.changed = Changed::No;
            wanted.ring_changed = Changed::No;
            wanted.written = store.last_written(column);
            wanted.light = Ask::NotAsked;
            self.due.push(column);
            return;
        }
        let Some(wanted) = self.wanted.remove(&column) else {
            return;
        };
        store.check_written(column);
        let Some(Content { mut stored, source }) = wanted.content else {
            return;
        };
        let relit = light.is_some();
        if let Some(light) = light {
            for section in light.sections {
                let Some(index) = section
                    .y
                    .checked_sub(stored.min_section_y)
                    .and_then(|index| usize::try_from(index).ok())
                else {
                    continue;
                };
                if let Some(held) = stored.sections.get_mut(index) {
                    held.block_light = Some(section.block_light);
                    held.sky_light = Some(section.sky_light);
                }
            }
        }
        if let Source::DataLayer(version) = source
            && relit
        {
            store.put_lit(column, version, &stored);
        }
        store.view(column, stored, wanted.delivery);
    }

    pub(crate) fn note_block_changes(
        &mut self,
        changes: impl IntoIterator<Item = BlockChange>,
        lit_by_data_layer: impl Fn(ColumnPos) -> bool,
        store: &ColumnStoreLink,
        lights: Lights,
    ) {
        for BlockChange { pos, state } in changes {
            let column = ColumnPos::from(pos);
            if self.lit_world.contains(&column) {
                self.light_edits
                    .push(ColdLightEdit::SetBlock { pos, state });
            }
            if let Some(wanted) = self.wanted.get_mut(&column)
                && wanted
                    .content
                    .as_ref()
                    .is_some_and(|content| content.source == Source::Dimension)
            {
                wanted.changed = Changed::Yes;
            }
            if lights == Lights::No {
                continue;
            }
            for near in column.square(1) {
                match self.wanted.get_mut(&near) {
                    Some(wanted) if wanted.light == Ask::Asked => {
                        wanted.ring_changed = Changed::Yes;
                    }
                    Some(_) => {}
                    None => {
                        if lit_by_data_layer(near) {
                            self.relight(near, store);
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn take_store_answers(&mut self, store: &mut ColumnStoreLink, lights: Lights) {
        while let Some(fetched) = store.next_fetched() {
            let column = fetched.column;
            if !self.reads_store(column) {
                continue;
            }
            match fetched.found {
                Ok(chunk) => {
                    self.arrive(
                        column,
                        chunk.chunk,
                        Source::DataLayer(chunk.version),
                        lights,
                    );
                }
                Err(NoColumn::AskAgain) => {
                    self.fetching.remove(&column);
                    self.recheck_ring(column);
                }
                Err(NoColumn::Refused) => {
                    self.fetching.remove(&column);
                    self.drop_wanted(column, store);
                    if self.is_viewed(column) {
                        self.failed.insert(column);
                    }
                }
            }
        }
    }

    pub(crate) fn take_snapshots(
        &mut self,
        dim_row: Option<(&ColumnLoading, &ColumnIndex, &DimensionTypeConfig)>,
        snapshots: &ColumnSnapshots,
        store: &mut ColumnStoreLink,
        lights: Lights,
        pending: &mut Vec<ColumnPos>,
    ) {
        pending.extend(
            self.fetching
                .iter()
                .filter(|(_, from)| **from == FetchFrom::Dimension)
                .map(|(column, _)| *column),
        );
        pending.sort_unstable();
        for column in pending.drain(..) {
            let Some((_, index, _)) = dim_row.filter(|(loading, ..)| {
                loading.is_column_loaded(column) && !store.is_refused(column)
            }) else {
                self.fetching.remove(&column);
                self.fetch(column, None, store);
                continue;
            };
            let stored = index.get(&column).and_then(|slot| match lights {
                Lights::Yes => snapshots.take_unlit(slot.entity),
                Lights::No => snapshots.take(slot.entity),
            });
            if let Some(stored) = stored {
                self.arrive(column, stored, Source::Dimension, lights);
            }
        }
    }

    pub(crate) fn take_light(
        &mut self,
        loading: Option<&ColumnLoading>,
        store: &mut ColumnStoreLink,
    ) {
        for light in mem::take(&mut self.lit) {
            let column = light.column;
            let Some(wanted) = self
                .wanted
                .get_mut(&column)
                .filter(|wanted| wanted.light == Ask::Asked)
            else {
                continue;
            };
            if wanted.ring_changed == Changed::Yes {
                wanted.ring_changed = Changed::No;
                wanted.light = Ask::NotAsked;
                self.due.push(column);
                continue;
            }
            self.finish(column, Some(light), loading, store);
        }
    }

    pub(crate) fn move_wanted(
        &mut self,
        loading: Option<&ColumnLoading>,
        store: &mut ColumnStoreLink,
        lights: Lights,
        pending: &mut Vec<ColumnPos>,
    ) {
        mem::swap(&mut self.due, pending);
        pending.sort_unstable();
        pending.dedup();
        for column in pending.drain(..) {
            let Some(wanted) = self.wanted.get(&column) else {
                continue;
            };
            let Some(content) = &wanted.content else {
                self.fetch(column, loading, store);
                continue;
            };
            if wanted.light != Ask::NotAsked {
                continue;
            }
            let keeps_light = content.stored.is_lit() && wanted.delivery == Delivery::Version;
            if lights == Lights::No || keeps_light {
                self.finish(column, None, loading, store);
                continue;
            }
            let mut ring_held = true;
            for neighbour in column.square(1) {
                if !self.lit_world.contains(&neighbour) {
                    ring_held = false;
                    self.fetch(neighbour, loading, store);
                }
            }
            if ring_held && let Some(wanted) = self.wanted.get_mut(&column) {
                wanted.light = Ask::Asked;
                self.light_awaits.push(column);
            }
        }
    }
}

pub(crate) fn is_loaded(loading: Option<&ColumnLoading>, column: ColumnPos) -> bool {
    loading.is_some_and(|loading| loading.is_column_loaded(column))
}

fn check_left_columns(
    old: &[ChunkTrackingView],
    new: &[ChunkTrackingView],
    store: &mut ColumnStoreLink,
) {
    visit_left_columns(old, new, |column| store.check_written(column));
}

struct Span {
    min: i32,
    max: i32,
}

impl Span {
    fn around(center: i32, reach: i32) -> Self {
        Self {
            min: center.saturating_sub(reach),
            max: center.saturating_add(reach),
        }
    }
}

fn visit_left_columns(
    old: &[ChunkTrackingView],
    new: &[ChunkTrackingView],
    mut visit: impl FnMut(ColumnPos),
) {
    for view in old {
        if new.contains(view) {
            continue;
        }
        let reach = i32::from(view.distance).saturating_add(1);
        let xs = Span::around(view.center.x, reach);
        let zs = Span::around(view.center.z, reach);
        let successor = new.iter().min_by_key(|candidate| {
            i64::from(candidate.center.x.abs_diff(view.center.x))
                + i64::from(candidate.center.z.abs_diff(view.center.z))
        });
        let kept = successor.and_then(|successor| {
            let reach = i32::from(successor.distance).saturating_add(1);
            let kept_xs = Span::around(successor.center.x, reach);
            let kept_zs = Span::around(successor.center.z, reach);
            let overlaps = kept_xs.min <= xs.max
                && kept_xs.max >= xs.min
                && kept_zs.min <= zs.max
                && kept_zs.max >= zs.min;
            overlaps.then_some((kept_xs, kept_zs))
        });
        let mut left = |x_min: i32, x_max: i32, z_min: i32, z_max: i32| {
            for x in x_min..=x_max {
                for z in z_min..=z_max {
                    let column = ColumnPos::new(x, z);
                    if !new.iter().any(|view| view.reaches(column, 1)) {
                        visit(column);
                    }
                }
            }
        };
        let Some((kept_xs, kept_zs)) = kept else {
            left(xs.min, xs.max, zs.min, zs.max);
            continue;
        };
        let inner_xs = Span {
            min: xs.min.max(kept_xs.min),
            max: xs.max.min(kept_xs.max),
        };
        let inner_zs = Span {
            min: zs.min.max(kept_zs.min),
            max: zs.max.min(kept_zs.max),
        };
        if inner_xs.min > xs.min {
            left(xs.min, inner_xs.min - 1, zs.min, zs.max);
        }
        if inner_xs.max < xs.max {
            left(inner_xs.max + 1, xs.max, zs.min, zs.max);
        }
        if inner_zs.min > zs.min {
            left(inner_xs.min, inner_xs.max, zs.min, inner_zs.min - 1);
        }
        if inner_zs.max < zs.max {
            left(inner_xs.min, inner_xs.max, inner_zs.max + 1, zs.max);
        }
    }
}

#[derive(Clone, Debug)]
pub enum ColdLightEdit {
    Load {
        pos: SectionPos,
        blocks: ChunkBlocks,
    },
    Unload {
        pos: SectionPos,
    },
    SetBlock {
        pos: BlockPos,
        state: BlockStateId,
    },
}

struct Wanted {
    delivery: Delivery,
    content: Option<Content>,
    light: Ask,
    written: Option<ChunkVersion>,
    changed: Changed,
    ring_changed: Changed,
}

struct Content {
    stored: StoredColumn,
    source: Source,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FetchFrom {
    Dimension,
    Store,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Dimension,
    DataLayer(ChunkVersion),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    NotAsked,
    Asked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Changed {
    No,
    Yes,
}

impl Wanted {
    fn new(delivery: Delivery, written: Option<ChunkVersion>) -> Self {
        Self {
            delivery,
            content: None,
            light: Ask::NotAsked,
            written,
            changed: Changed::No,
            ring_changed: Changed::No,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stored_columns_landing::tests::empty_chunk;

    fn brute_force(old: &[ChunkTrackingView], new: &[ChunkTrackingView]) -> Vec<ColumnPos> {
        let mut columns = Vec::new();
        for view in old {
            if new.contains(view) {
                continue;
            }
            let reach = i32::from(view.distance) + 1;
            for x in view.center.x - reach..=view.center.x + reach {
                for z in view.center.z - reach..=view.center.z + reach {
                    let column = ColumnPos::new(x, z);
                    if !new.iter().any(|view| view.reaches(column, 1)) {
                        columns.push(column);
                    }
                }
            }
        }
        columns.sort_unstable();
        columns
    }

    fn view(x: i32, z: i32, distance: u8) -> ChunkTrackingView {
        ChunkTrackingView::new(ColumnPos::new(x, z), distance, 1)
    }

    #[test]
    fn a_dimension_without_generation_reads_a_column_outside_its_loaded_area() {
        let column = ColumnPos::new(40, 0);
        let mut store = ColumnStoreLink::default();
        let mut production = ColumnProduction::default();
        let mut views = vec![view(40, 0, 2)];
        production.screen(&mut views, None, &mut store);
        assert!(production.want(column, &store));
        let mut pending = Vec::new();
        let loading = ColumnLoading::bounded(0..=0);
        production.move_wanted(Some(&loading), &mut store, Lights::No, &mut pending);

        assert!(production.reads_store(column));
        let mut sent = Vec::new();
        store.take_sent(&mut sent);
        assert!(
            matches!(sent.as_slice(), [crate::column_store::ColumnStoreInput::Get { key }] if *key == column)
        );

        store.take_read(column);
        store.push_fetched(column, Err(NoColumn::Refused));
        production.take_store_answers(&mut store, Lights::No);
        assert!(production.is_idle(), "a missing column leaves no work");
        assert_eq!(production.take_dropped().as_slice(), [column]);
    }

    #[derive(Clone, Copy, Debug)]
    enum WhileUnlit {
        StaysCold,
        Loads,
        LoadsAndChanges,
    }

    #[test]
    fn a_generated_column_that_loads_before_its_light_is_never_put_or_sent_from_the_generated_copy()
    {
        use crate::column_light::ColumnLight;
        use mcrs_engine_store::StoreInput;

        let column = ColumnPos::new(0, 0);
        let cases = [
            (WhileUnlit::StaysCold, 1),
            (WhileUnlit::Loads, 0),
            (WhileUnlit::LoadsAndChanges, 0),
        ];
        for (while_unlit, delivered) in cases {
            let mut store = ColumnStoreLink::default();
            store.generate_through_world();
            let mut production = ColumnProduction::default();
            production.screen(&mut vec![view(0, 0, 2)], None, &mut store);
            assert!(production.want(column, &store));
            let mut loading = ColumnLoading::bounded(0..=0);
            let mut pending = Vec::new();
            production.move_wanted(Some(&loading), &mut store, Lights::Yes, &mut pending);
            store.push_fetched(column, Ok(empty_chunk()));
            production.take_store_answers(&mut store, Lights::Yes);
            production.move_wanted(Some(&loading), &mut store, Lights::Yes, &mut pending);
            for near in column.square(1).filter(|near| *near != column) {
                store.push_fetched(near, Ok(empty_chunk()));
            }
            production.take_store_answers(&mut store, Lights::Yes);
            production.move_wanted(Some(&loading), &mut store, Lights::Yes, &mut pending);
            assert!(
                production.take_light_awaits().any(|asked| asked == column),
                "an unlit generated column with its ring waits for light, {while_unlit:?}"
            );
            if let WhileUnlit::Loads | WhileUnlit::LoadsAndChanges = while_unlit {
                loading = ColumnLoading::bounded(0..=0).with_tickets([column]);
            }
            if let WhileUnlit::LoadsAndChanges = while_unlit {
                production.note_block_changes(
                    [BlockChange {
                        pos: BlockPos::new(0, 0, 0),
                        state: BlockStateId::AIR,
                    }],
                    |_| false,
                    &store,
                    Lights::Yes,
                );
            }
            let mut sent = Vec::new();
            store.take_sent(&mut sent);
            sent.clear();

            production.lit(ColumnLight {
                column,
                sections: Vec::new(),
            });
            production.take_light(Some(&loading), &mut store);

            store.take_sent(&mut sent);
            let puts = sent
                .iter()
                .filter(|input| matches!(input, StoreInput::Put { key, .. } if *key == column))
                .count();
            let views = store
                .take_viewed()
                .filter(|viewed| viewed.column == column)
                .count();
            assert_eq!(
                (puts, views),
                (delivered, delivered),
                "the lit generated column is put and sent only while no dimension holds it, {while_unlit:?}"
            );
        }
    }

    #[test]
    fn a_block_change_relights_only_the_columns_that_a_view_reaches() {
        let changed = ColumnPos::new(2, 0);
        for (viewed, relit) in [
            (view(0, 0, 3), vec![1, 2, 3]),
            (view(0, 0, 2), vec![1, 2]),
            (view(40, 0, 2), vec![]),
        ] {
            let mut store = ColumnStoreLink::default();
            let mut production = ColumnProduction::default();
            production.screen(&mut vec![viewed], None, &mut store);
            production.note_block_changes(
                [BlockChange {
                    pos: BlockPos::new(changed.x << 4, 0, 0),
                    state: BlockStateId::AIR,
                }],
                |near| near.z == 0,
                &store,
                Lights::Yes,
            );
            let mut wanted: Vec<i32> = production.wanted.keys().map(|near| near.x).collect();
            wanted.sort_unstable();
            assert_eq!(wanted, relit, "{viewed:?}");
        }
    }

    #[test]
    fn moved_views_visit_the_columns_the_brute_force_visits() {
        let cases: [(&[ChunkTrackingView], &[ChunkTrackingView]); 7] = [
            (&[view(0, 0, 6)], &[view(1, 0, 6)]),
            (&[view(0, 0, 6)], &[view(-3, 2, 6)]),
            (&[view(0, 0, 6)], &[view(100, 100, 6)]),
            (&[view(0, 0, 6)], &[view(0, 0, 3)]),
            (&[view(0, 0, 3)], &[view(2, 0, 6)]),
            (&[view(0, 0, 6)], &[]),
            (
                &[view(0, 0, 4), view(20, 0, 4)],
                &[view(1, 0, 4), view(5, 0, 4)],
            ),
        ];
        for (old, new) in cases {
            let mut visited = Vec::new();
            visit_left_columns(old, new, |column| visited.push(column));
            visited.sort_unstable();
            assert_eq!(visited, brute_force(old, new), "old {old:?} new {new:?}");
        }
    }
}
