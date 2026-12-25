use std::collections::BTreeMap;
use std::mem;
use std::num::NonZeroU32;

use crate::crowd_view::Crowd;
use crate::tile_reach::{MAX_RANGE, Place, TileReach};
use crate::tile_stream::TileStream;
use crate::view::View;
use crate::viewer::{HoldChange, Viewer};
use mcrs_engine_crowd::{Chooser, CrowdGrid, Limits};
use mcrs_engine_tile_delta::{
    Body, CrowdTable, EntityEvent, Hold, ReplicationCodec, SubjectEvent, TileDelta, TileDeltas,
    ViewerBytes, ViewerId, ViewerOutput, ViewerPart, WorldOutput,
};
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::TileKey;

#[derive(Debug)]
pub struct Muxer<C> {
    codec: C,
    tile_width: NonZeroU32,
    tiles: BTreeMap<TileKey, TileStream>,
    homes: BTreeMap<EntityId, Home>,
    viewers: BTreeMap<ViewerId, Viewer>,
    loose: Vec<ViewerOutput>,
    owed: Vec<ViewerBytes>,
    limits: Option<Limits>,
    grid: CrowdGrid,
    revision: u64,
    table: CrowdTable,
    chooser: Chooser,
    started: Vec<EntityId>,
    picks: Vec<u32>,
    outputs: usize,
    scratch_viewers: Vec<ViewerId>,
    scratch_tiles: Vec<TileKey>,
    tick: u64,
    ranges: BTreeMap<EntityId, u32>,
    range_bounds: Option<RangeBounds>,
    tracked_bounds: Option<RangeBounds>,
    is_unwritten: bool,
    merged_ticks: u64,
    touches: Vec<TileTouch>,
    spare_touches: Vec<TileTouch>,
    departed: Vec<EntityId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Home {
    tile: TileKey,
    hidden: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RangeBounds {
    min: u32,
    max: u32,
}

#[derive(Debug)]
struct TileTouch {
    tile: TileKey,
    crossed: Vec<EntityId>,
    renewed: Vec<EntityId>,
    moved: Vec<EntityId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Retrack {
    All,
    Moved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Passage {
    Appears,
    Vanishes,
    Renews,
    Stays,
    Unseen,
}

#[derive(Default)]
struct Settled {
    gained: BTreeMap<ViewerId, Vec<EntityId>>,
    lost: BTreeMap<ViewerId, Vec<EntityId>>,
}

impl Settled {
    fn record(&mut self, viewer: ViewerId, change: Option<HoldChange>) {
        match change {
            Some(HoldChange::Gained(subject)) => {
                self.gained.entry(viewer).or_default().push(subject);
            }
            Some(HoldChange::Lost(subject)) => self.lost.entry(viewer).or_default().push(subject),
            None => {}
        }
    }

    fn renew(&mut self, viewer: ViewerId, subject: EntityId) {
        let gained = self.gained.entry(viewer).or_default();
        if gained.contains(&subject) {
            return;
        }
        self.lost.entry(viewer).or_default().push(subject);
        gained.push(subject);
    }
}

impl<C: ReplicationCodec> Muxer<C> {
    #[must_use]
    pub fn new(codec: C, tile_width: NonZeroU32, limits: Option<Limits>) -> Self {
        Self {
            codec,
            tile_width,
            tiles: BTreeMap::new(),
            homes: BTreeMap::new(),
            viewers: BTreeMap::new(),
            loose: Vec::new(),
            owed: Vec::new(),
            limits,
            grid: CrowdGrid::default(),
            revision: 0,
            table: CrowdTable::default(),
            chooser: Chooser::default(),
            started: Vec::new(),
            picks: Vec::new(),
            outputs: 0,
            scratch_viewers: Vec::new(),
            scratch_tiles: Vec::new(),
            tick: 0,
            ranges: BTreeMap::new(),
            range_bounds: None,
            tracked_bounds: None,
            is_unwritten: false,
            merged_ticks: 0,
            touches: Vec::new(),
            spare_touches: Vec::new(),
            departed: Vec::new(),
        }
    }

    #[cfg(test)]
    pub(crate) fn shown(&self, viewer: ViewerId) -> &mcrs_engine_crowd::ShownSet {
        self.viewers[&viewer].shown()
    }

    #[cfg(test)]
    fn codec_mut(&mut self) -> &mut C {
        &mut self.codec
    }

    pub fn receive(&mut self, input: C::Input) {
        self.codec.receive(input);
    }

    pub fn publish(&mut self, deltas: &TileDeltas<C::Data>) {
        self.absorb(deltas);
        self.write();
    }

    pub(crate) fn absorb(&mut self, deltas: &TileDeltas<C::Data>) {
        if self.is_unwritten {
            self.merged_ticks = self.merged_ticks.wrapping_add(1);
        } else {
            self.table.clear();
            self.is_unwritten = true;
        }
        self.tick = deltas.tick.wrapping_sub(self.merged_ticks);
        for delta in &deltas.tiles {
            self.codec.apply(self.tick, delta);
            self.take_in(delta);
        }
    }

    fn write(&mut self) {
        self.is_unwritten = false;
        self.send_crowd();
        let retrack = if self.range_bounds == self.tracked_bounds {
            Retrack::Moved
        } else {
            Retrack::All
        };
        self.tracked_bounds = self.range_bounds;
        self.track(retrack);
        let mut owed = mem::take(&mut self.owed);
        self.codec.finish_tick(self.tick, &mut owed);
        for ViewerBytes { viewer, mut chunks } in owed.drain(..) {
            match self.viewers.get_mut(&viewer) {
                Some(state) => state.receive(&mut chunks),
                None => self.loose.push(ViewerOutput {
                    viewer,
                    part: ViewerPart::Chunks(chunks),
                }),
            }
        }
        self.owed = owed;
    }

    pub fn subscribe(&mut self, viewer: ViewerId, view: View) {
        self.viewers
            .entry(viewer)
            .and_modify(|state| state.retarget(view))
            .or_insert_with(|| Viewer::new(view));
        if self.is_unwritten {
            return;
        }
        self.send_choice(viewer);
        let mut settled = Settled::default();
        self.retrack(viewer, Retrack::Moved, &mut settled);
        self.send_settled(settled);
    }

    pub fn unsubscribe(&mut self, viewer: ViewerId) {
        let Some(mut state) = self.viewers.remove(&viewer) else {
            return;
        };
        self.codec.hold(viewer, Hold::Forget, &mut Vec::new());
        for tile in state.watched_tiles() {
            if let Some(stream) = self.tiles.get_mut(&tile) {
                stream.watchers.remove(&viewer);
            }
            self.forget_if_empty(tile);
        }
        let parts = state.take_parts();
        self.loose
            .extend(parts.map(|part| ViewerOutput { viewer, part }));
    }

    pub fn take_output(&mut self) -> WorldOutput {
        if self.is_unwritten {
            self.write();
        }
        let Self { viewers, loose, .. } = self;
        let mut outputs = mem::take(loose);
        outputs.reserve(self.outputs);
        for (&viewer, state) in viewers {
            let parts = state.take_parts();
            outputs.extend(parts.map(|part| ViewerOutput { viewer, part }));
        }
        self.outputs = outputs.len();
        WorldOutput {
            batch: self.table.take_batch(&mut self.picks),
            viewers: outputs,
        }
    }

    fn send_crowd(&mut self) {
        for subject in self.started.drain(..) {
            self.codec.start_body(subject);
        }
        self.codec.write_news(self.tick, &mut self.table);
        let crowd = Crowd {
            grid: &self.grid,
            table: &self.table,
            limits: self.limits,
            viewers: self.viewers.len(),
            revision: self.revision,
            tick: self.tick,
        };
        for (&viewer, state) in &mut self.viewers {
            state.plan(
                viewer,
                &self.codec,
                self.tile_width,
                crowd,
                &mut self.chooser,
            );
        }
        for state in self.viewers.values() {
            state.write_changes(&mut self.codec, &mut self.table);
        }
        for state in self.viewers.values_mut() {
            state.assemble(&self.table, self.tick, &mut self.picks);
        }
    }

    fn send_choice(&mut self, viewer: ViewerId) {
        let viewers = self.viewers.len();
        let Some(state) = self.viewers.get_mut(&viewer) else {
            return;
        };
        let crowd = Crowd {
            grid: &self.grid,
            table: &self.table,
            limits: self.limits,
            viewers,
            revision: self.revision,
            tick: self.tick,
        };
        state.choose_again(
            viewer,
            &self.codec,
            self.tile_width,
            crowd,
            &mut self.chooser,
        );
        state.write_changes(&mut self.codec, &mut self.table);
        state.assemble_changes(&self.table, &mut self.picks);
    }

    fn take_in(&mut self, delta: &TileDelta<C::Data>) {
        let tile = delta.tile;
        let mut touch = self.spare_touches.pop().unwrap_or_else(|| TileTouch {
            tile,
            crossed: Vec::new(),
            renewed: Vec::new(),
            moved: Vec::new(),
        });
        touch.tile = tile;
        for SubjectEvent { subject, event } in &delta.events {
            let subject = *subject;
            let passage = passage(&mut self.homes, tile, subject, event);
            let stream = self.tiles.entry(tile).or_default();
            let range = match passage {
                Passage::Unseen => continue,
                Passage::Appears => self.ranges.get(&subject).copied().or_else(|| {
                    self.codec
                        .tracking_range(subject)
                        .map(|range| range.min(MAX_RANGE))
                }),
                Passage::Vanishes => stream
                    .range_of(subject)
                    .or_else(|| self.ranges.get(&subject).copied()),
                Passage::Renews | Passage::Stays => stream.range_of(subject),
            };
            if let Some(range) = range {
                match passage {
                    Passage::Appears => {
                        stream.insert_ranged(subject, range);
                        let is_known = self.ranges.insert(subject, range).is_some();
                        if is_known && matches!(event, EntityEvent::Spawn(_)) {
                            touch.renewed.push(subject);
                        }
                        self.range_bounds = Some(match self.range_bounds {
                            Some(bounds) => RangeBounds {
                                min: bounds.min.min(range),
                                max: bounds.max.max(range),
                            },
                            None => RangeBounds {
                                min: range,
                                max: range,
                            },
                        });
                        touch.crossed.push(subject);
                    }
                    Passage::Vanishes => {
                        stream.remove_ranged(subject);
                        if matches!(event, EntityEvent::Despawn) {
                            self.departed.push(subject);
                        }
                        touch.crossed.push(subject);
                    }
                    Passage::Renews => {
                        touch.crossed.push(subject);
                        touch.renewed.push(subject);
                    }
                    Passage::Stays if matches!(event, EntityEvent::Move(_)) => {
                        touch.moved.push(subject);
                    }
                    Passage::Stays | Passage::Unseen => {}
                }
                continue;
            }
            if self.codec.tracking_range(subject).is_none() {
                self.take_in_player(subject, event, passage);
            }
        }
        if touch.crossed.is_empty() && touch.moved.is_empty() {
            self.spare_touches.push(touch);
        } else {
            self.touches.push(touch);
        }
        self.forget_if_empty(tile);
    }

    fn take_in_player(
        &mut self,
        subject: EntityId,
        event: &EntityEvent<C::Data>,
        passage: Passage,
    ) {
        match (passage, event) {
            (Passage::Vanishes, EntityEvent::Hide | EntityEvent::Despawn) => {
                if !self.homes.get(&subject).is_some_and(|home| !home.hidden)
                    && self.grid.remove(subject)
                {
                    self.table.change_body(subject, Body::Gone);
                    self.revision = self.revision.wrapping_add(1);
                }
                return;
            }
            (Passage::Renews, _) => {
                self.table.change_body(subject, Body::Renewed);
                self.started.push(subject);
            }
            (Passage::Appears, EntityEvent::Spawn(_) | EntityEvent::Show) => {
                if self.table.body(subject) == Body::Gone {
                    self.table.change_body(subject, Body::Renewed);
                }
                self.started.push(subject);
            }
            (Passage::Appears, _) | (Passage::Stays, EntityEvent::Move(_)) => {}
            _ => return,
        }
        if let Some(position) = self.codec.position(subject) {
            self.grid.place(subject, position);
            self.revision = self.revision.wrapping_add(1);
        }
    }

    fn track(&mut self, retrack: Retrack) {
        let mut settled = Settled::default();
        let mut viewers = mem::take(&mut self.scratch_viewers);
        viewers.clear();
        viewers.extend(self.viewers.keys().copied());
        for &viewer in &viewers {
            self.retrack(viewer, retrack, &mut settled);
        }
        self.scratch_viewers = viewers;

        let mut touches = mem::take(&mut self.touches);
        let bounds = self.range_bounds;
        for touch in &touches {
            let Some(stream) = self.tiles.get(&touch.tile) else {
                continue;
            };
            for &viewer in &stream.watchers {
                let Some(state) = self.viewers.get_mut(&viewer) else {
                    continue;
                };
                let Some(reach) = state.reach(touch.tile) else {
                    continue;
                };
                for &subject in &touch.crossed {
                    let place = self.homes.get(&subject).and_then(|home| {
                        let range = self.tiles.get(&home.tile)?.range_of(subject)?;
                        Some(Place::new(state.reach(home.tile)?, range))
                    });
                    settled.record(viewer, state.track(&self.codec, subject, place));
                }
                for &subject in &touch.renewed {
                    if state.holds(subject) {
                        settled.renew(viewer, subject);
                    }
                }
                let on_edge = bounds.is_some_and(|bounds| {
                    reach.can_reach(bounds.max) && !reach.is_inside(bounds.min)
                });
                if !on_edge {
                    continue;
                }
                for &subject in &touch.moved {
                    let Some(range) = stream.range_of(subject) else {
                        continue;
                    };
                    let place = Some(Place::new(reach, range));
                    settled.record(viewer, state.track(&self.codec, subject, place));
                }
            }
        }
        for mut touch in touches.drain(..) {
            self.forget_if_empty(touch.tile);
            touch.crossed.clear();
            touch.renewed.clear();
            touch.moved.clear();
            self.spare_touches.push(touch);
        }
        self.touches = touches;
        let mut departed = mem::take(&mut self.departed);
        for subject in departed.drain(..) {
            if !self.homes.contains_key(&subject) {
                self.ranges.remove(&subject);
            }
        }
        self.departed = departed;
        self.send_settled(settled);
    }

    fn retrack(&mut self, viewer: ViewerId, retrack: Retrack, settled: &mut Settled) {
        let Some(state) = self.viewers.get(&viewer) else {
            return;
        };
        let position = state.position(&self.codec, self.tile_width);
        if retrack == Retrack::Moved && state.moved_little(position) {
            return;
        }
        let bounds = self.range_bounds;
        let max = bounds.map_or(0, |bounds| bounds.max);
        let Some(state) = self.viewers.get_mut(&viewer) else {
            return;
        };
        let old = state.retrack(position, self.tile_width, max);
        let inside = |reach: Option<&TileReach>| {
            bounds.is_some_and(|bounds| reach.is_some_and(|reach| reach.is_inside(bounds.min)))
        };
        let mut judged = mem::take(&mut self.scratch_tiles);
        judged.clear();
        for (tile, reach) in state.reaches() {
            let was = old.get(&tile);
            if was.is_none() {
                self.tiles.entry(tile).or_default().watchers.insert(viewer);
            }
            let stays_inside = retrack == Retrack::Moved && inside(was) && inside(Some(&reach));
            if !stays_inside {
                judged.push(tile);
            }
        }
        let first_dropped = judged.len();
        for &tile in old.keys() {
            if state.reach(tile).is_none() {
                if let Some(stream) = self.tiles.get_mut(&tile) {
                    stream.watchers.remove(&viewer);
                }
                judged.push(tile);
            }
        }
        for &tile in &judged {
            let Some(stream) = self.tiles.get(&tile) else {
                continue;
            };
            let reach = state.reach(tile);
            for entry in &stream.ranged {
                let place = reach.map(|reach| Place::new(reach, entry.range));
                settled.record(viewer, state.track(&self.codec, entry.subject, place));
            }
        }
        for &tile in judged.get(first_dropped..).unwrap_or_default() {
            if self.tiles.get(&tile).is_some_and(TileStream::is_empty) {
                self.tiles.remove(&tile);
            }
        }
        self.scratch_tiles = judged;
    }

    fn send_settled(&mut self, settled: Settled) {
        for (viewer, subjects) in settled.lost {
            self.send_removal(viewer, &subjects);
        }
        for (viewer, gains) in settled.gained {
            let Some(state) = self.viewers.get_mut(&viewer) else {
                continue;
            };
            for subject in gains {
                state.hold(&mut self.codec, viewer, Hold::Gain { subject });
            }
        }
    }

    fn send_removal(&mut self, viewer: ViewerId, subjects: &[EntityId]) {
        if subjects.is_empty() {
            return;
        }
        let mut chunks = Vec::new();
        self.codec
            .hold(viewer, Hold::Lose { subjects }, &mut chunks);
        if let Some(state) = self.viewers.get_mut(&viewer) {
            state.receive(&mut chunks);
        }
    }

    fn forget_if_empty(&mut self, tile: TileKey) {
        if self.tiles.get(&tile).is_some_and(TileStream::is_empty) {
            self.tiles.remove(&tile);
        }
    }
}

fn passage<D>(
    homes: &mut BTreeMap<EntityId, Home>,
    tile: TileKey,
    subject: EntityId,
    event: &EntityEvent<D>,
) -> Passage {
    let shown = Home {
        tile,
        hidden: false,
    };
    let home = homes.get_mut(&subject);
    match event {
        EntityEvent::Spawn(_) => {
            homes.insert(subject, shown);
            Passage::Appears
        }
        EntityEvent::Enter { .. } => {
            let home = homes.entry(subject).or_insert(shown);
            home.tile = tile;
            if home.hidden {
                Passage::Unseen
            } else {
                Passage::Appears
            }
        }
        EntityEvent::Leave { to } => {
            if let Some(home) = home.filter(|home| home.tile == tile) {
                home.tile = *to;
            }
            Passage::Vanishes
        }
        EntityEvent::Despawn => {
            if home.is_some_and(|home| home.tile == tile) {
                homes.remove(&subject);
            }
            Passage::Vanishes
        }
        EntityEvent::Hide => match home {
            Some(home) if home.tile == tile && !home.hidden => {
                home.hidden = true;
                Passage::Vanishes
            }
            _ => Passage::Unseen,
        },
        EntityEvent::Show => match home {
            Some(home) if home.tile == tile && home.hidden => {
                home.hidden = false;
                Passage::Appears
            }
            _ => Passage::Unseen,
        },
        EntityEvent::Respawn => match home {
            Some(home) if home.tile == tile && !home.hidden => Passage::Renews,
            _ => Passage::Unseen,
        },
        EntityEvent::Move(_) | EntityEvent::Data(_) => {
            if home.is_some_and(|home| home.hidden) {
                Passage::Unseen
            } else {
                Passage::Stays
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use bytes::Bytes;
    use mcrs_engine_crowd::Band;
    use mcrs_engine_tile_delta::Part;

    use crate::view::TileRadius;

    #[derive(Default)]
    struct TextCodec {
        moved: BTreeMap<Band, BTreeSet<EntityId>>,
        owed: Vec<ViewerBytes>,
        ranges: BTreeMap<EntityId, u32>,
        positions: BTreeMap<EntityId, [f64; 3]>,
        behind: Option<ViewerId>,
    }

    impl ReplicationCodec for TextCodec {
        type Data = ();
        type Input = Option<ViewerId>;

        fn apply(&mut self, _tick: u64, delta: &TileDelta<()>) {
            for SubjectEvent { subject, event } in &delta.events {
                match event {
                    EntityEvent::Move(()) => {
                        for band in Band::ALL {
                            self.moved.entry(band).or_default().insert(*subject);
                        }
                    }
                    EntityEvent::Spawn(()) => {
                        let center = [delta.tile.x, delta.tile.y, delta.tile.z];
                        self.positions
                            .entry(*subject)
                            .or_insert(center.map(|axis| (f64::from(axis) + 0.5) * 32.0));
                    }
                    _ => {}
                }
            }
        }

        fn start_body(&mut self, subject: EntityId) {
            for moved in self.moved.values_mut() {
                moved.remove(&subject);
            }
        }

        fn write_news(&mut self, tick: u64, table: &mut CrowdTable) {
            for (&band, moved) in &mut self.moved {
                for subject in moved.extract_if(.., |subject| band.is_due(*subject, tick)) {
                    table.write(subject, Part::Update(band), |bytes| {
                        bytes.extend_from_slice(format!("move {};", subject.0).as_bytes());
                    });
                }
            }
        }

        fn write_removal(&mut self, subject: EntityId, table: &mut CrowdTable) {
            table.write(subject, Part::Removal, |bytes| {
                bytes.extend_from_slice(format!("remove {};", subject.0).as_bytes());
            });
        }

        fn write_spawn(&mut self, subject: EntityId, table: &mut CrowdTable) {
            table.put_spawn(subject, Bytes::from(format!("bundle {};", subject.0)));
        }

        fn hold(&mut self, viewer: ViewerId, change: Hold<'_>, chunks: &mut Vec<Bytes>) {
            match change {
                Hold::Gain { subject } => {
                    chunks.push(Bytes::from(format!("bundle {};", subject.0)));
                }
                Hold::Lose { subjects } => {
                    let ids: Vec<String> = subjects.iter().map(|id| id.0.to_string()).collect();
                    chunks.push(Bytes::from(format!("remove {};", ids.join(","))));
                }
                Hold::Forget => self.owed.retain(|owed| owed.viewer != viewer),
            }
        }

        fn finish_tick(&mut self, _tick: u64, out: &mut Vec<ViewerBytes>) {
            out.append(&mut self.owed);
        }

        fn receive(&mut self, behind: Option<ViewerId>) {
            self.behind = behind;
        }

        fn tracking_range(&self, subject: EntityId) -> Option<u32> {
            self.ranges.get(&subject).copied()
        }

        fn position(&self, subject: EntityId) -> Option<[f64; 3]> {
            self.positions.get(&subject).copied()
        }

        fn is_behind(&self, viewer: ViewerId) -> bool {
            self.behind == Some(viewer)
        }
    }

    const ORIGIN: TileKey = TileKey::new(0, 0, 0);
    const FAR: TileKey = TileKey::new(10, 0, 0);
    const FAR_CENTER: [f64; 3] = [336.0, 16.0, 16.0];

    fn muxer() -> Muxer<TextCodec> {
        muxer_with(None)
    }

    fn muxer_with(limits: Option<Limits>) -> Muxer<TextCodec> {
        Muxer::new(TextCodec::default(), NonZeroU32::new(32).unwrap(), limits)
    }

    fn view(center: TileKey, subject: Option<u64>) -> View {
        View {
            center,
            radius: TileRadius::new(1, 0, 1),
            subject: subject.map(EntityId),
        }
    }

    fn event(subject: u64, event: EntityEvent<()>) -> SubjectEvent<()> {
        SubjectEvent {
            subject: EntityId(subject),
            event,
        }
    }

    fn publish(muxer: &mut Muxer<TextCodec>, tick: u64, tiles: Vec<TileDelta<()>>) {
        muxer.publish(&TileDeltas { tick, tiles });
        muxer.publish(&TileDeltas {
            tick: tick + 1,
            tiles: Vec::new(),
        });
    }

    fn at(tile: TileKey, events: Vec<SubjectEvent<()>>) -> Vec<TileDelta<()>> {
        vec![TileDelta { tile, events }]
    }

    fn text(muxer: &mut Muxer<TextCodec>) -> BTreeMap<u64, String> {
        let WorldOutput { batch, viewers } = muxer.take_output();
        let mut texts = BTreeMap::new();
        for output in viewers {
            let bytes: Vec<u8> = match output.part {
                ViewerPart::Chunks(chunks) => chunks.concat(),
                ViewerPart::Picks(picks) => {
                    let rows = batch.picks(&picks).iter();
                    rows.flat_map(|&row| batch.table.row(row))
                        .copied()
                        .collect()
                }
            };
            let text: &mut String = texts.entry(output.viewer.0).or_default();
            text.push_str(&String::from_utf8(bytes).unwrap());
        }
        texts
    }

    #[test]
    fn new_viewer_gets_spawns_then_moves_never_its_own_subject() {
        let mut muxer = muxer();
        let spawns = vec![
            event(1, EntityEvent::Spawn(())),
            event(2, EntityEvent::Spawn(())),
        ];
        publish(&mut muxer, 0, at(ORIGIN, spawns));

        muxer.subscribe(ViewerId(7), view(ORIGIN, Some(1)));
        assert_eq!(text(&mut muxer), BTreeMap::from([(7, "bundle 2;".into())]));

        let moves = vec![
            event(1, EntityEvent::Move(())),
            event(2, EntityEvent::Move(())),
        ];
        publish(&mut muxer, 2, at(ORIGIN, moves));
        assert_eq!(text(&mut muxer), BTreeMap::from([(7, "move 2;".into())]));
    }

    #[test]
    fn a_player_that_goes_is_removed_where_it_leaves_and_spawned_where_it_comes() {
        let mut muxer = muxer();
        muxer.subscribe(ViewerId(1), view(ORIGIN, None));
        muxer.subscribe(ViewerId(2), view(FAR, None));
        publish(
            &mut muxer,
            0,
            at(ORIGIN, vec![event(5, EntityEvent::Spawn(()))]),
        );
        text(&mut muxer);

        muxer.codec_mut().positions.insert(EntityId(5), FAR_CENTER);
        let crossing = vec![
            TileDelta {
                tile: ORIGIN,
                events: vec![event(5, EntityEvent::Leave { to: FAR })],
            },
            TileDelta {
                tile: FAR,
                events: vec![
                    event(5, EntityEvent::Enter { from: ORIGIN }),
                    event(5, EntityEvent::Move(())),
                ],
            },
        ];
        publish(&mut muxer, 2, crossing);

        assert_eq!(
            text(&mut muxer),
            BTreeMap::from([(1, "remove 5;".into()), (2, "bundle 5;".into())])
        );
    }

    #[test]
    fn a_viewer_that_moves_away_gets_the_removal_of_the_subjects_it_no_longer_sees() {
        let mut muxer = muxer();
        publish(
            &mut muxer,
            0,
            at(ORIGIN, vec![event(3, EntityEvent::Spawn(()))]),
        );
        muxer.subscribe(ViewerId(1), view(ORIGIN, None));
        text(&mut muxer);

        muxer.subscribe(ViewerId(1), view(FAR, None));
        assert_eq!(text(&mut muxer), BTreeMap::from([(1, "remove 3;".into())]));
    }

    #[test]
    fn the_bytes_of_a_viewer_that_leaves_still_come_out_and_none_after_them() {
        let mut muxer = muxer();
        publish(
            &mut muxer,
            0,
            at(ORIGIN, vec![event(3, EntityEvent::Spawn(()))]),
        );
        muxer.subscribe(ViewerId(4), view(ORIGIN, None));
        muxer.codec_mut().owed.push(ViewerBytes {
            viewer: ViewerId(4),
            chunks: vec![Bytes::from_static(b"later;")],
        });

        muxer.unsubscribe(ViewerId(4));
        publish(&mut muxer, 2, Vec::new());

        assert_eq!(text(&mut muxer), BTreeMap::from([(4, "bundle 3;".into())]));
    }

    #[test]
    fn a_spawn_bundle_is_written_once_and_shared_by_all_viewers() {
        let mut muxer = muxer();
        for viewer in 1..=3 {
            muxer.subscribe(ViewerId(viewer), view(ORIGIN, None));
        }
        publish(
            &mut muxer,
            0,
            at(ORIGIN, vec![event(9, EntityEvent::Spawn(()))]),
        );
        let outputs = muxer.take_output().viewers;
        let chunks: Vec<*const u8> = outputs
            .iter()
            .filter_map(|output| match &output.part {
                ViewerPart::Chunks(chunks) => Some(chunks),
                ViewerPart::Picks(_) => None,
            })
            .flatten()
            .map(|chunk| chunk.as_ptr())
            .collect();
        assert_eq!(chunks, [chunks[0]; 3]);
    }

    const SMALL: Limits = Limits {
        shown: 20,
        full_rate: 8,
    };

    fn a_row_of(players: u64, muxer: &mut Muxer<TextCodec>) {
        let positions =
            (1..=players).map(|subject| (EntityId(subject), [subject as f64, 0.0, 0.0]));
        muxer.codec_mut().positions.extend(positions);
        publish(muxer, 0, at(ORIGIN, spawns(players)));
    }

    fn spawns(players: u64) -> Vec<SubjectEvent<()>> {
        (1..=players)
            .map(|subject| event(subject, EntityEvent::Spawn(())))
            .collect()
    }

    #[test]
    fn a_viewer_in_a_dense_crowd_sees_the_nearest_players() {
        let mut muxer = muxer_with(Some(SMALL));
        a_row_of(60, &mut muxer);
        muxer.codec_mut().positions.insert(EntityId(100), [0.0; 3]);
        muxer.subscribe(ViewerId(1), view(ORIGIN, Some(100)));
        assert_eq!(
            held_by(&text(&mut muxer)[&1], "bundle "),
            (1..=20).collect()
        );

        let far_end = [61.0, 0.0, 0.0];
        muxer.codec_mut().positions.insert(EntityId(100), far_end);
        for tick in 2..20 {
            publish(&mut muxer, 2 * tick, Vec::new());
        }
        let sent = text(&mut muxer).remove(&1).unwrap();
        assert_eq!(held_by(&sent, "remove "), (1..=20).collect());
        assert_eq!(held_by(&sent, "bundle "), (41..=60).collect());
    }

    #[test]
    fn a_viewer_with_a_backlog_gains_no_player_until_it_is_clear() {
        for (limits, players) in [(None, 400), (Some(Limits::default()), 5)] {
            let mut muxer = muxer_with(limits);
            muxer.subscribe(ViewerId(1), view(ORIGIN, None));
            muxer.receive(Some(ViewerId(1)));
            publish(&mut muxer, 0, at(ORIGIN, spawns(players)));
            for tick in 1..6 {
                publish(&mut muxer, 2 * tick, Vec::new());
            }
            assert_eq!(text(&mut muxer), BTreeMap::new());

            muxer.receive(None);
            publish(&mut muxer, 12, Vec::new());
            publish(&mut muxer, 14, Vec::new());
            let sent = text(&mut muxer).remove(&1).unwrap();
            assert_eq!(held_by(&sent, "bundle "), (1..=players).collect());
        }
    }

    #[test]
    fn many_viewers_of_a_few_players_do_not_all_plan_in_each_tick() {
        const PLAYERS: u64 = 40;
        const TURNS: u64 = 10;
        for (viewers, first_turn) in [(4, 4..=4), (2000, 100..=300)] {
            let mut muxer = muxer();
            a_row_of(PLAYERS, &mut muxer);
            for viewer in 0..viewers {
                muxer.subscribe(ViewerId(viewer), view(ORIGIN, None));
            }
            text(&mut muxer);

            let mut told = Vec::new();
            for tick in 2..2 + TURNS {
                let tiles = if tick == 2 {
                    let joined = EntityId(PLAYERS + 1);
                    muxer.codec_mut().positions.insert(joined, [0.0; 3]);
                    at(ORIGIN, vec![event(joined.0, EntityEvent::Spawn(()))])
                } else {
                    Vec::new()
                };
                muxer.publish(&TileDeltas { tick, tiles });
                told.push(text(&mut muxer).len() as u64);
            }

            assert_eq!(told.iter().sum::<u64>(), viewers, "{told:?}");
            assert!(first_turn.contains(&told[0]), "{told:?}");
        }
    }

    #[test]
    fn a_viewer_without_limits_sees_each_player_in_reach_at_the_full_rate() {
        const PLAYERS: u64 = 400;
        let mut muxer = muxer();
        publish(&mut muxer, 0, at(ORIGIN, spawns(PLAYERS)));
        muxer.subscribe(ViewerId(1), view(ORIGIN, None));
        let everybody: BTreeSet<u64> = (1..=PLAYERS).collect();
        let first = text(&mut muxer).remove(&1).unwrap();
        assert_eq!(held_by(&first, "bundle "), everybody);

        let moves = || (1..=PLAYERS).map(|subject| event(subject, EntityEvent::Move(())));
        for tick in 1..9 {
            publish(&mut muxer, 2 * tick, at(ORIGIN, moves().collect()));
            let sent = text(&mut muxer).remove(&1).unwrap();
            assert_eq!(held_by(&sent, "move "), everybody);
            assert_eq!(sent.matches(';').count(), everybody.len());
        }

        let mut walk = |tick, past_the_reach: f64| {
            let position = [48.0 + past_the_reach, 16.0, 16.0];
            muxer.codec_mut().positions.insert(EntityId(7), position);
            let step = vec![event(7, EntityEvent::Move(()))];
            publish(&mut muxer, tick, at(ORIGIN, step));
            for later in 1..5 {
                publish(&mut muxer, tick + 2 * later, Vec::new());
            }
            text(&mut muxer).remove(&1).unwrap_or_default()
        };
        assert_eq!(walk(18, 7.5), "move 7;", "inside the margin");
        assert_eq!(held_by(&walk(28, 8.5), "remove "), BTreeSet::from([7]));
        assert_eq!(walk(38, 7.5), "", "a player in the margin does not enter");
        assert_eq!(walk(48, -0.5), "bundle 7;move 7;");
    }

    #[test]
    fn hidden_subjects_take_no_place_of_the_visible_ones() {
        const HIDDEN: u64 = 500;
        const NEXT: TileKey = TileKey::new(1, 0, 0);
        let mut muxer = muxer();
        muxer.subscribe(ViewerId(1), view(ORIGIN, None));
        let spawns = (1..=HIDDEN)
            .flat_map(|subject| {
                [
                    event(subject, EntityEvent::Spawn(())),
                    event(subject, EntityEvent::Hide),
                ]
            })
            .chain((501..=520).map(|subject| event(subject, EntityEvent::Spawn(()))))
            .collect();
        publish(&mut muxer, 0, at(ORIGIN, spawns));
        publish(&mut muxer, 2, Vec::new());
        assert_eq!(
            held_by(&text(&mut muxer)[&1], "bundle "),
            (501..=520).collect(),
            "the viewer holds every visible subject and no hidden one"
        );

        let crossing = vec![
            TileDelta {
                tile: ORIGIN,
                events: vec![event(7, EntityEvent::Leave { to: NEXT })],
            },
            TileDelta {
                tile: NEXT,
                events: vec![
                    event(7, EntityEvent::Enter { from: ORIGIN }),
                    event(7, EntityEvent::Move(())),
                ],
            },
        ];
        publish(&mut muxer, 4, crossing);
        assert_eq!(
            text(&mut muxer),
            BTreeMap::new(),
            "a hidden subject stays hidden in the next tile"
        );

        publish(&mut muxer, 6, at(NEXT, vec![event(7, EntityEvent::Show)]));
        assert_eq!(
            held_by(&text(&mut muxer)[&1], "bundle "),
            BTreeSet::from([7]),
            "a shown subject spawns in the tile where it stands"
        );

        publish(&mut muxer, 8, at(NEXT, vec![event(7, EntityEvent::Hide)]));
        assert_eq!(text(&mut muxer), BTreeMap::from([(1, "remove 7;".into())]));

        let unknown = [EntityEvent::Hide, EntityEvent::Show].map(|shown| event(900, shown));
        publish(&mut muxer, 10, at(NEXT, unknown.into()));
        assert_eq!(
            text(&mut muxer),
            BTreeMap::new(),
            "a subject that did not spawn takes no place"
        );
    }

    #[test]
    fn a_respawn_renews_a_shown_player_once_and_shows_no_other() {
        const NEXT: TileKey = TileKey::new(1, 0, 0);
        let mut muxer = muxer_with(Some(SMALL));
        a_row_of(60, &mut muxer);
        muxer.codec_mut().positions.insert(EntityId(100), [0.0; 3]);
        muxer.subscribe(ViewerId(1), view(ORIGIN, Some(100)));
        text(&mut muxer);

        let respawn = |subject| at(ORIGIN, vec![event(subject, EntityEvent::Respawn)]);
        publish(&mut muxer, 2, respawn(10));
        let renewed = BTreeMap::from([(1, "remove 10;bundle 10;".into())]);
        assert_eq!(text(&mut muxer), renewed);

        publish(&mut muxer, 4, respawn(50));
        assert_eq!(text(&mut muxer), BTreeMap::new(), "50 is not shown");

        let crossing = vec![
            TileDelta {
                tile: ORIGIN,
                events: vec![event(10, EntityEvent::Leave { to: NEXT })],
            },
            TileDelta {
                tile: NEXT,
                events: vec![
                    event(10, EntityEvent::Enter { from: ORIGIN }),
                    event(10, EntityEvent::Respawn),
                ],
            },
        ];
        publish(&mut muxer, 6, crossing);
        assert_eq!(text(&mut muxer), renewed, "a respawn in the next tile");
    }

    #[test]
    fn a_ranged_subject_that_respawns_is_removed_and_then_spawned() {
        let mut muxer = muxer();
        let spawn = spawn_ranged(&mut muxer, 1000, 4.5, 4.5);
        let tile = spawn.tile;
        muxer.subscribe(ViewerId(1), view(ORIGIN, None));
        publish(&mut muxer, 0, vec![spawn]);
        text(&mut muxer);

        publish(
            &mut muxer,
            2,
            at(tile, vec![event(1000, EntityEvent::Respawn)]),
        );
        assert_eq!(
            text(&mut muxer),
            BTreeMap::from([(1, "remove 1000;bundle 1000;".into())])
        );

        let edge = TileKey::new(5, 0, 0);
        let stand = |muxer: &mut Muxer<TextCodec>, past_the_range: f64| {
            let x = 16.0 + f64::from(RANGE) + past_the_range;
            let positions = &mut muxer.codec_mut().positions;
            positions.insert(EntityId(1000), [x, 0.0, 16.0]);
        };
        stand(&mut muxer, -0.5);
        let crossing = vec![
            TileDelta {
                tile,
                events: vec![event(1000, EntityEvent::Leave { to: edge })],
            },
            TileDelta {
                tile: edge,
                events: vec![event(1000, EntityEvent::Enter { from: tile })],
            },
        ];
        publish(&mut muxer, 4, crossing);
        stand(&mut muxer, 0.5);
        publish(
            &mut muxer,
            6,
            at(edge, vec![event(1000, EntityEvent::Move(()))]),
        );
        assert_eq!(text(&mut muxer), BTreeMap::new());
        publish(
            &mut muxer,
            8,
            at(edge, vec![event(1000, EntityEvent::Respawn)]),
        );
        assert_eq!(
            text(&mut muxer),
            BTreeMap::from([(1, "remove 1000;bundle 1000;".into())]),
            "a respawn between the entry range and the keep range keeps the hold"
        );
    }

    const RANGE: u32 = 160;

    fn spawn_ranged(muxer: &mut Muxer<TextCodec>, subject: u64, x: f64, z: f64) -> TileDelta<()> {
        let codec = muxer.codec_mut();
        codec.ranges.insert(EntityId(subject), RANGE);
        codec.positions.insert(EntityId(subject), [x, 0.0, z]);
        TileDelta {
            tile: TileKey::new((x / 32.0).floor() as i32, 0, (z / 32.0).floor() as i32),
            events: vec![event(subject, EntityEvent::Spawn(()))],
        }
    }

    fn held_by(text: &str, token: &str) -> BTreeSet<u64> {
        text.split(';')
            .filter_map(|part| part.strip_prefix(token))
            .flat_map(|ids| ids.split(','))
            .map(|id| id.trim().parse().unwrap())
            .collect()
    }

    #[test]
    fn a_viewer_holds_each_ranged_subject_within_its_range_whatever_the_crowd() {
        for (limits, shown) in [(None, 299), (Some(Limits::default()), 64)] {
            check_ranged_subjects_in_a_crowd(limits, shown);
        }
    }

    fn check_ranged_subjects_in_a_crowd(limits: Option<Limits>, shown: usize) {
        let mut muxer = muxer_with(limits);
        muxer
            .codec_mut()
            .positions
            .insert(EntityId(1), [0.5, 0.0, 0.5]);
        let mut tiles = at(ORIGIN, spawns(300));
        let mut expected = BTreeSet::new();
        let mut near = BTreeSet::new();
        let mut subject = 1000;
        for x in (-200..=200).step_by(8) {
            for z in (-200..=200).step_by(8) {
                let (x, z) = (f64::from(x) + 0.25, f64::from(z) + 0.75);
                tiles.push(spawn_ranged(&mut muxer, subject, x, z));
                let distance = (x - 0.5).hypot(z - 0.5);
                if distance <= f64::from(RANGE) {
                    expected.insert(subject);
                }
                if distance <= 16.0 {
                    near.insert(subject);
                }
                subject += 1;
            }
        }
        publish(&mut muxer, 0, tiles);

        muxer.subscribe(ViewerId(1), view(ORIGIN, Some(1)));
        let bundles = held_by(&text(&mut muxer)[&1], "bundle ");

        let ranged: BTreeSet<u64> = bundles.iter().copied().filter(|id| *id >= 1000).collect();
        assert!(
            expected.len() > 1000,
            "the scene puts more than 1,000 subjects in range"
        );
        assert!(
            near.len() > 10 && near.is_subset(&ranged),
            "the nearest subjects are held"
        );
        assert_eq!(
            ranged, expected,
            "exactly the ranged subjects within the range"
        );
        assert_eq!(
            bundles.len() - ranged.len(),
            shown,
            "the players of the first plan with {limits:?}"
        );
    }

    #[test]
    fn ranged_subject_is_removed_out_of_range_and_spawned_on_return() {
        let mut muxer = muxer();
        let home = TileKey::new(-1, 0, 0);
        muxer
            .codec_mut()
            .positions
            .insert(EntityId(1), [-5.0, 0.0, 0.5]);
        let mut tiles = at(home, vec![event(1, EntityEvent::Spawn(()))]);
        tiles.push(spawn_ranged(&mut muxer, 2000, 150.0, 0.5));
        publish(&mut muxer, 0, tiles);
        muxer.subscribe(ViewerId(1), view(home, Some(1)));
        assert_eq!(text(&mut muxer)[&1], "bundle 2000;");

        let edge = TileKey::new(4, 0, 0);
        let walk = |muxer: &mut Muxer<TextCodec>, tick: u64, x: f64, tiles: Vec<TileDelta<()>>| {
            muxer
                .codec_mut()
                .positions
                .insert(EntityId(2000), [x, 0.0, 0.5]);
            publish(muxer, tick, tiles);
            text(muxer).remove(&1).unwrap_or_default()
        };
        let moved = || at(edge, vec![event(2000, EntityEvent::Move(()))]);
        assert_eq!(walk(&mut muxer, 2, 154.9, moved()), "");
        assert_eq!(walk(&mut muxer, 4, 156.0, moved()), "", "inside the margin");
        assert_eq!(walk(&mut muxer, 6, 156.6, moved()), "remove 2000;");
        assert_eq!(walk(&mut muxer, 8, 154.0, moved()), "bundle 2000;");

        let far = TileKey::new(6, 0, 0);
        let crossing = vec![
            TileDelta {
                tile: edge,
                events: vec![event(2000, EntityEvent::Leave { to: far })],
            },
            TileDelta {
                tile: far,
                events: vec![event(2000, EntityEvent::Enter { from: edge })],
            },
        ];
        assert_eq!(walk(&mut muxer, 10, 200.0, crossing), "remove 2000;");
    }
}
