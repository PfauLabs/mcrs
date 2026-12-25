use std::collections::{BTreeMap, BTreeSet};
use std::mem;
use std::num::NonZeroU32;

use bytes::Bytes;

use crate::crowd_view::{Crowd, CrowdView, Pace};
use crate::tile_reach;
use crate::tile_reach::{Place, Point, TileReach};
use crate::view::View;
use mcrs_engine_crowd::{Chooser, Viewpoint};
use mcrs_engine_tile_delta::{CrowdTable, Hold, Part, ReplicationCodec, ViewerId, ViewerPart};
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::TileKey;

#[derive(Debug)]
pub(crate) struct Viewer {
    view: View,
    crowd: CrowdView,
    held: BTreeSet<EntityId>,
    parts: Vec<ViewerPart>,
    chunks: Vec<Bytes>,
    region: BTreeMap<TileKey, TileReach>,
    tracked_at: Option<Point>,
}

impl Viewer {
    pub(crate) fn new(view: View) -> Self {
        Self {
            view,
            crowd: CrowdView::default(),
            held: BTreeSet::new(),
            parts: Vec::new(),
            chunks: Vec::new(),
            region: BTreeMap::new(),
            tracked_at: None,
        }
    }

    pub(crate) fn retarget(&mut self, view: View) {
        self.view = view;
    }

    pub(crate) fn watched_tiles(&self) -> impl Iterator<Item = TileKey> + '_ {
        self.region.keys().copied()
    }

    pub(crate) fn take_parts(&mut self) -> impl Iterator<Item = ViewerPart> + '_ {
        self.close_chunks();
        self.parts.drain(..)
    }

    fn close_chunks(&mut self) {
        if !self.chunks.is_empty() {
            self.parts
                .push(ViewerPart::Chunks(mem::take(&mut self.chunks)));
        }
    }

    fn close_picks(&mut self, start: usize, picks: &[u32]) {
        let bounds = u32::try_from(start)
            .ok()
            .zip(u32::try_from(picks.len()).ok());
        if let Some((start, end)) = bounds.filter(|(start, end)| start < end) {
            self.close_chunks();
            self.parts.push(ViewerPart::Picks(start..end));
        }
    }

    pub(crate) fn receive(&mut self, chunks: &mut Vec<Bytes>) {
        self.chunks.append(chunks);
    }

    pub(crate) fn hold<C: ReplicationCodec>(
        &mut self,
        codec: &mut C,
        viewer: ViewerId,
        change: Hold<'_>,
    ) {
        codec.hold(viewer, change, &mut self.chunks);
    }

    fn viewpoint<C: ReplicationCodec>(&self, codec: &C, tile_width: NonZeroU32) -> Viewpoint {
        let own = self.view.subject;
        let center = self.view.center;
        let position = own
            .and_then(|subject| codec.position(subject))
            .unwrap_or_else(|| {
                [center.x, center.y, center.z]
                    .map(|axis| (f64::from(axis) + 0.5) * f64::from(tile_width.get()))
            });
        Viewpoint {
            position,
            own,
            reach: u32::from(self.view.radius.x).saturating_mul(tile_width.get()),
        }
    }

    pub(crate) fn position<C: ReplicationCodec>(&self, codec: &C, tile_width: NonZeroU32) -> Point {
        let [x, _, z] = self.viewpoint(codec, tile_width).position;
        Point { x, z }
    }

    pub(crate) fn plan<C: ReplicationCodec>(
        &mut self,
        viewer: ViewerId,
        codec: &C,
        tile_width: NonZeroU32,
        crowd: Crowd<'_>,
        chooser: &mut Chooser,
    ) {
        self.crowd.settle_bodies(crowd.table);
        self.choose(viewer, codec, tile_width, crowd, chooser);
    }

    pub(crate) fn choose_again<C: ReplicationCodec>(
        &mut self,
        viewer: ViewerId,
        codec: &C,
        tile_width: NonZeroU32,
        crowd: Crowd<'_>,
        chooser: &mut Chooser,
    ) {
        self.crowd.forget_changes();
        self.choose(viewer, codec, tile_width, crowd, chooser);
    }

    fn choose<C: ReplicationCodec>(
        &mut self,
        viewer: ViewerId,
        codec: &C,
        tile_width: NonZeroU32,
        crowd: Crowd<'_>,
        chooser: &mut Chooser,
    ) {
        let viewpoint = self.viewpoint(codec, tile_width);
        let pace = if codec.is_behind(viewer) {
            Pace::Behind
        } else {
            Pace::Normal
        };
        self.crowd
            .plan_if_due(viewer, crowd, viewpoint, pace, chooser);
    }

    pub(crate) fn write_changes<C: ReplicationCodec>(&self, codec: &mut C, table: &mut CrowdTable) {
        for &subject in self.crowd.dropped() {
            if table.part(subject, Part::Removal).is_empty() {
                codec.write_removal(subject, table);
            }
        }
        for &subject in self.crowd.gained() {
            if table.spawn(subject).is_none() {
                codec.write_spawn(subject, table);
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn shown(&self) -> &mcrs_engine_crowd::ShownSet {
        self.crowd.shown()
    }

    pub(crate) fn assemble(&mut self, table: &CrowdTable, tick: u64, picks: &mut Vec<u32>) {
        let start = picks.len();
        self.crowd.append_news(table, tick, picks);
        self.close_picks(start, picks);
        self.crowd.append_spawns(table, &mut self.chunks);
        let start = picks.len();
        self.crowd.append_first_signals(table, picks);
        self.close_picks(start, picks);
    }

    pub(crate) fn assemble_changes(&mut self, table: &CrowdTable, picks: &mut Vec<u32>) {
        let start = picks.len();
        self.crowd.append_removals(table, picks);
        self.close_picks(start, picks);
        self.crowd.append_spawns(table, &mut self.chunks);
    }

    pub(crate) fn moved_little(&self, position: Point) -> bool {
        self.tracked_at.is_some_and(|at| {
            (at.x - position.x).hypot(at.z - position.z) < tile_reach::RETRACK_STEP
        })
    }

    pub(crate) fn retrack(
        &mut self,
        position: Point,
        tile_width: NonZeroU32,
        range: u32,
    ) -> BTreeMap<TileKey, TileReach> {
        let width = f64::from(tile_width.get());
        let region = tile_reach::region(position, &self.view, width, range);
        self.tracked_at = Some(position);
        mem::replace(&mut self.region, region)
    }

    pub(crate) fn reach(&self, tile: TileKey) -> Option<TileReach> {
        self.region.get(&tile).copied()
    }

    pub(crate) fn reaches(&self) -> impl Iterator<Item = (TileKey, TileReach)> + '_ {
        self.region.iter().map(|(&tile, &reach)| (tile, reach))
    }

    fn wants<C: ReplicationCodec>(
        &self,
        codec: &C,
        subject: EntityId,
        place: Option<Place>,
    ) -> bool {
        let Some(place) = place else {
            return false;
        };
        if Some(subject) == self.view.subject {
            return false;
        }
        let held = self.held.contains(&subject);
        place.tracks(held, || {
            let viewer = self.tracked_at?;
            let [x, _, z] = codec.position(subject)?;
            Some((x - viewer.x).hypot(z - viewer.z))
        })
    }

    pub(crate) fn track<C: ReplicationCodec>(
        &mut self,
        codec: &C,
        subject: EntityId,
        place: Option<Place>,
    ) -> Option<HoldChange> {
        let wanted = self.wants(codec, subject, place);
        let held = self.held.contains(&subject);
        match (wanted, held) {
            (true, false) => {
                self.held.insert(subject);
                Some(HoldChange::Gained(subject))
            }
            (false, true) => {
                self.held.remove(&subject);
                Some(HoldChange::Lost(subject))
            }
            _ => None,
        }
    }

    pub(crate) fn holds(&self, subject: EntityId) -> bool {
        self.held.contains(&subject)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum HoldChange {
    Gained(EntityId),
    Lost(EntityId),
}
