use std::collections::BinaryHeap;

use bevy::platform::collections::HashSet;
use bevy::platform::time::Instant;
use bevy::prelude::*;
use bevy::tasks::{Task, futures::check_ready};
use mcrs_minecraft_client_column::{Column, Columns};
use mcrs_minecraft_client_column_cache::{ColumnChange, ColumnStore};
use mcrs_minecraft_engine_column_lifecycle::{ColumnStage, TraceEvent};
use mcrs_minecraft_mesh_format::pack::SECTION_SIZE;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_voxel::{BlockPos, ColumnPos, LocalPos, SectionPos};

use crate::block_catalog::BlockCatalog;
use crate::cave::NO_SLOT;
use crate::column_tints::ColumnTints;
use crate::section_drawn::SectionDrawn;
use crate::sections::{Resident, Sections, Work};
use crate::stream_focus::StreamFocus;
use mcrs_minecraft_mesh::arena::{Arena, Block};
use mcrs_minecraft_mesh::{Scratch, SectionMesh};
use mcrs_minecraft_mesh_format::pack::QUAD_WORDS;
use mcrs_minecraft_mesh_format::{Draw, DrawKind, Group, QuadFormat};
use mcrs_minecraft_render_layout::SectionDesc;
use mcrs_minecraft_render_terrain::{Budget, FACE_BYTES, Placement, Upload, Uploads};

const HYSTERESIS: f32 = (16 * SECTION_SIZE) as f32;

type MeshingSection = ([i32; 3], u32, Task<(SectionMesh, Scratch)>);
type FarthestResidents = ([i32; 3], BinaryHeap<(u32, [i32; 3])>);

#[derive(Resource)]
pub struct Loader {
    columns: usize,
    sections_total: usize,
    sections: Sections,
    stale: HashSet<[i32; 3]>,
    geometry: Vec<Placement>,
    replaced: Vec<Resident>,
    retired_blocks: Vec<Block>,
    meshing: Vec<MeshingSection>,
    landed: Vec<Landed>,
    scratches: Vec<Scratch>,
    buckets: [DrawBucket; DrawKind::COUNT],
    owners: Vec<[i32; 3]>,
    slots: usize,
    free_slots: Vec<u32>,
    slots_used: u32,
    dirty: bool,
    anchor: Vec3,
    evicted: usize,
    farthest: Option<FarthestResidents>,
    quads: Arena,
    models: Arena,
    faces: Arena,
    groups: Arena,
    trace: Vec<TraceEvent>,
}

struct DrawBucket {
    groups: Vec<Group>,
    block: Block,
    quads_end: u32,
    dead: usize,
    dead_quads: u64,
    touched: Vec<(u32, u32)>,
    rebuild: bool,
    starved: bool,
}

impl Loader {
    pub fn new(budget: &Budget) -> Self {
        Self {
            columns: 0,
            sections_total: 0,
            sections: Sections::default(),
            stale: HashSet::new(),
            geometry: Vec::new(),
            replaced: Vec::new(),
            retired_blocks: Vec::new(),
            meshing: Vec::new(),
            landed: Vec::new(),
            scratches: Vec::new(),
            buckets: std::array::from_fn(|_| DrawBucket::new()),
            owners: vec![[0; 3]; budget.sections],
            slots: budget.sections,
            free_slots: Vec::new(),
            slots_used: 0,
            dirty: false,
            anchor: Vec3::splat(f32::MAX),
            evicted: 0,
            farthest: None,
            quads: Arena::new(budget.quads),
            models: Arena::new(budget.models),
            faces: Arena::new(budget.faces),
            groups: Arena::new(budget.groups),
            trace: Vec::new(),
        }
    }

    pub fn drain_traces(&mut self) -> impl Iterator<Item = TraceEvent> + '_ {
        self.trace.drain(..)
    }

    pub fn has_traces(&self) -> bool {
        !self.trace.is_empty()
    }

    pub fn clear_traces(&mut self) {
        self.trace.clear();
    }

    pub(crate) fn trace_change(&mut self, change: &ColumnChange, at: Instant) {
        match *change {
            ColumnChange::Departed(pos, _) => self.trace.push(TraceEvent::Forget(pos)),
            ColumnChange::Arrived(pos, _) => {
                self.trace
                    .push(TraceEvent::mark(pos, ColumnStage::Received, at));
            }
            _ => {}
        }
    }

    pub(crate) fn status(&self, uploads_waiting: usize) -> Status {
        Status {
            columns: self.columns,
            sections: self.sections.resident_count(),
            sections_total: self.sections_total,
            evicted: self.evicted,
            quads: self.quads.held() as f32 / self.quads.capacity() as f32,
            models: self.models.held() as f32 / self.models.capacity() as f32,
            faces: self.faces.held() as f32 / self.faces.capacity() as f32,
            groups: self.groups.held() as f32 / self.groups.capacity() as f32,
            queued: self.sections.queued(),
            meshing: self.meshing.len(),
            uploads_waiting,
        }
    }

    #[must_use]
    pub(crate) fn idle(&self) -> bool {
        self.meshing.is_empty() && !self.dirty && self.sections.queued() == 0
    }

    pub(crate) fn reanchor(&mut self, eye: Vec3, focus: &StreamFocus) {
        if eye.distance(self.anchor) > HYSTERESIS {
            self.anchor = eye;
            self.requeue_deferred(focus);
        }
    }

    pub(crate) fn mark_all_stale(&mut self) {
        let drawn = self.sections.residents().map(|(at, _)| at);
        let meshing = self.meshing.iter().map(|(at, _, _)| *at);
        self.stale.extend(drawn.chain(meshing));
    }

    pub(crate) fn place_ready(
        &mut self,
        store: &ColumnStore,
        focus: &StreamFocus,
        drawn: &mut Messages<SectionDrawn>,
        trace_at: Option<Instant>,
    ) {
        let mut landed = std::mem::take(&mut self.landed);
        self.meshing
            .retain_mut(|(at, slot, task)| match check_ready(task) {
                Some(done) => {
                    landed.push((*at, *slot, done));
                    false
                }
                None => true,
            });
        for (at, slot, (mesh, scratch)) in landed.drain(..) {
            self.scratches.push(scratch);
            if self.discard_orphan(at, slot, store, focus) {
                continue;
            }
            self.land(mesh, slot, focus, drawn, trace_at);
        }
        self.landed = landed;
        self.remesh_stale(store, focus, drawn);
    }

    #[must_use]
    pub(crate) fn meshing_room(&self, in_flight: usize) -> usize {
        in_flight.saturating_sub(self.meshing.len())
    }

    pub(crate) fn start_meshing(
        &mut self,
        at: [i32; 3],
        slot: u32,
        spawn: impl FnOnce(Scratch) -> Task<(SectionMesh, Scratch)>,
    ) {
        let scratch = self.scratches.pop().unwrap_or_default();
        self.sections.start_meshing(at);
        self.meshing.push((at, slot, spawn(scratch)));
    }

    fn surrounded(&self, pos: ColumnPos, store: &ColumnStore) -> bool {
        (-1..=1).all(|dz| (-1..=1).all(|dx| store.holds(ColumnPos::new(pos.x + dx, pos.z + dz))))
    }

    fn meshable(&self, at: [i32; 3], store: &ColumnStore) -> bool {
        !self.sections.is_meshing(at)
            && store
                .stored_blocks(SectionPos::new(at[0], at[1], at[2]))
                .is_some()
            && self.surrounded(ColumnPos::new(at[0], at[2]), store)
    }

    pub fn meshed_around(&self, store: &ColumnStore, center: ColumnPos, radius: i32) -> bool {
        let Some(extent) = store.extent() else {
            return false;
        };
        let sections = i32::try_from(extent.sections().get()).unwrap_or(i32::MAX);
        let heights = extent.min_section_y()..extent.min_section_y().saturating_add(sections);
        center.square(radius).all(|column| {
            store.holds(column)
                && heights.clone().all(|y| {
                    let at = [column.x, y, column.z];
                    self.sections.work(at) == Work::Idle
                        && (self.sections.resident(at).is_some()
                            || store
                                .stored_blocks(SectionPos::new(at[0], at[1], at[2]))
                                .is_none())
                })
        })
    }

    pub(crate) fn camera_section_drawable(&self, store: &ColumnStore, focus: &StreamFocus) -> bool {
        let at = focus.section();
        let Some(extent) = store.extent() else {
            return false;
        };
        let sections = i32::try_from(extent.sections().get()).unwrap_or(i32::MAX);
        if !(extent.min_section_y()..extent.min_section_y().saturating_add(sections))
            .contains(&at[1])
        {
            return true;
        }
        if !self.surrounded(ColumnPos::new(at[0], at[2]), store) {
            return false;
        }
        self.sections.resident(at).is_some()
            || (self.sections.work(at) == Work::Idle
                && store
                    .stored_blocks(SectionPos::new(at[0], at[1], at[2]))
                    .is_none())
    }

    pub(crate) fn rebuild_blended(&mut self) {
        for (index, bucket) in self.buckets.iter_mut().enumerate() {
            if blended(index) && bucket.live() != 0 {
                bucket.rebuild = true;
                self.dirty = true;
            }
        }
    }

    pub(crate) fn enqueue(&mut self, at: [i32; 3], focus: &StreamFocus) {
        self.sections.enqueue(at, focus.section());
    }

    fn enqueue_around(
        &mut self,
        pos: ColumnPos,
        extent: ColumnLayout,
        store: &ColumnStore,
        focus: &StreamFocus,
    ) {
        for dz in -1..=1 {
            for dx in -1..=1 {
                let column = ColumnPos::new(pos.x + dx, pos.z + dz);
                if !self.surrounded(column, store) {
                    continue;
                }
                for step in 0..extent.sections().get() {
                    let at = [column.x, extent.min_section_y() + step as i32, column.z];
                    if self.sections.resident(at).is_none() && self.meshable(at, store) {
                        self.enqueue(at, focus);
                    }
                }
            }
        }
    }

    fn mark_stale_around(&mut self, at: BlockPos) {
        let section = SectionPos::from(at);
        let local = LocalPos::from(at);
        let reach = |coordinate: u8| {
            let low = if coordinate == 0 { -1 } else { 0 };
            let high = if usize::from(coordinate) == SectionPos::MASK {
                1
            } else {
                0
            };
            low..=high
        };
        for dy in reach(local.y()) {
            for dz in reach(local.z()) {
                for dx in reach(local.x()) {
                    self.stale
                        .insert([section.x + dx, section.y + dy, section.z + dz]);
                }
            }
        }
    }

    fn remesh_stale(
        &mut self,
        store: &ColumnStore,
        focus: &StreamFocus,
        drawn: &mut Messages<SectionDrawn>,
    ) {
        for at in std::mem::take(&mut self.stale) {
            if self.sections.is_meshing(at) {
                self.stale.insert(at);
            } else if self.meshable(at, store) {
                self.enqueue(at, focus);
            } else {
                self.evict(at, drawn);
            }
        }
    }

    fn discard_orphan(
        &mut self,
        at: [i32; 3],
        slot: u32,
        store: &ColumnStore,
        focus: &StreamFocus,
    ) -> bool {
        if self.sections.finish_meshing(at) != Some(true) {
            return false;
        }
        self.free_slots.push(slot);
        if self.meshable(at, store) {
            self.enqueue(at, focus);
        }
        true
    }

    fn requeue_deferred(&mut self, focus: &StreamFocus) {
        self.sections.requeue_deferred(focus.section());
    }

    pub(crate) fn take_wanted(
        &mut self,
        want: usize,
        store: &ColumnStore,
        focus: &StreamFocus,
    ) -> Vec<[i32; 3]> {
        if want == 0 || self.sections.queued() == 0 {
            return Vec::new();
        }
        let camera = focus.section();
        let mut taken = Vec::with_capacity(want);
        while taken.len() < want {
            let Some(at) = self.sections.pop_nearest(camera) else {
                break;
            };
            if self.meshable(at, store) {
                taken.push(at);
            }
        }
        taken
    }

    fn victim(&mut self, candidate: f32, focus: &StreamFocus) -> Option<[i32; 3]> {
        let camera = focus.section();
        if self
            .farthest
            .as_ref()
            .is_none_or(|(built, _)| *built != camera)
        {
            let heap = self
                .sections
                .residents()
                .map(|(at, _)| (heap_key(camera, at), at))
                .collect();
            self.farthest = Some((camera, heap));
        }
        let eye = focus.eye();
        let (_, heap) = self.farthest.as_mut()?;
        while let Some(&(_, at)) = heap.peek() {
            if self.sections.resident(at).is_none() {
                heap.pop();
                continue;
            }
            return worth_evicting(distance_from(eye, at), candidate).then(|| {
                heap.pop();
                at
            });
        }
        None
    }

    fn placed(&mut self, at: [i32; 3]) {
        if let Some((camera, heap)) = &mut self.farthest {
            heap.push((heap_key(*camera, at), at));
        }
    }

    pub(crate) fn take_slot(&mut self) -> Option<u32> {
        if let Some(slot) = self.free_slots.pop() {
            return Some(slot);
        }
        ((self.slots_used as usize) < self.slots).then(|| {
            self.slots_used += 1;
            self.slots_used - 1
        })
    }

    fn evict(&mut self, section: [i32; 3], drawn: &mut Messages<SectionDrawn>) {
        if let Some(held) = self.sections.take_resident(section) {
            self.release(section, held, drawn);
        }
    }

    fn release(&mut self, section: [i32; 3], held: Resident, drawn: &mut Messages<SectionDrawn>) {
        if held.slot != NO_SLOT {
            self.doom(&held);
            for (bucket, &(first, count)) in self.buckets.iter_mut().zip(&held.groups) {
                kill(bucket, first, count);
                bucket.touched.push((first, first + count));
            }
            self.free_slots.push(held.slot);
        }
        self.free_room(&held);
        drawn.write(SectionDrawn::Forgotten { section });
        self.evicted += 1;
    }

    fn doom(&mut self, held: &Resident) {
        for (bucket, &(first, count)) in self.buckets.iter_mut().zip(&held.groups) {
            if count == 0 {
                continue;
            }
            let dead_quads = bucket
                .groups
                .get(first as usize..first as usize + count as usize)
                .map_or(0, |groups| {
                    groups.iter().map(|group| u64::from(group.quad_count)).sum()
                });
            bucket.dead += count as usize;
            bucket.dead_quads = bucket.dead_quads.saturating_add(dead_quads);
            if bucket.dead * 2 >= bucket.groups.len()
                || bucket.dead_quads * 2 >= u64::from(bucket.quads_end)
            {
                bucket.rebuild = true;
            }
        }
        self.dirty = true;
    }

    fn free_room(&mut self, held: &Resident) {
        self.quads.free(held.quads);
        self.models.free(held.models);
        self.faces.free(held.faces);
    }

    pub(crate) fn adopt<'a>(
        &mut self,
        changes: impl IntoIterator<Item = &'a ColumnChange>,
        store: &ColumnStore,
        catalog: &mut BlockCatalog,
        tints: &mut ColumnTints,
        focus: &StreamFocus,
        drawn: &mut Messages<SectionDrawn>,
    ) {
        let extent = store.extent();
        for change in changes {
            match change {
                &ColumnChange::Departed(pos, ref column) => {
                    self.columns -= 1;
                    tints.forget(pos);
                    self.depart_column(pos, column, drawn);
                }
                &ColumnChange::Arrived(pos, ref column) => {
                    self.columns += 1;
                    tints.owe(pos);
                    self.count_sections(column, catalog);
                    if let Some(extent) = extent {
                        self.enqueue_around(pos, extent, store, focus);
                    }
                }
                &ColumnChange::Filled(at) => {
                    self.sections_total += 1;
                    tints.owe(ColumnPos::from(at));
                }
                ColumnChange::Signed(_) => {}
                &ColumnChange::Reblocked(at, state) => {
                    catalog.owe(state.number());
                    self.mark_stale_around(at);
                }
                &ColumnChange::Relit(pos, ref rows) => self.stale_lit_rows(pos, rows),
            }
        }
    }

    fn depart_column(
        &mut self,
        pos: ColumnPos,
        column: &Column,
        drawn: &mut Messages<SectionDrawn>,
    ) {
        for (sy, section) in column.sections() {
            if section.blocks.is_some() {
                self.sections_total -= 1;
            }
            let at = [pos.x, sy, pos.z];
            self.sections.depart(at);
            self.evict(at, drawn);
        }
    }

    fn count_sections(&mut self, column: &Column, catalog: &mut BlockCatalog) {
        for (_, section) in column.sections() {
            let Some(blocks) = &section.blocks else {
                continue;
            };
            self.sections_total += 1;
            for &state in &blocks.states {
                catalog.owe(state.number());
            }
        }
    }

    fn stale_lit_rows(&mut self, pos: ColumnPos, rows: &[i32]) {
        for &sy in rows {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    for dx in -1..=1 {
                        self.stale.insert([pos.x + dx, sy + dy, pos.z + dz]);
                    }
                }
            }
        }
    }

    fn reserve(&mut self, mesh: &SectionMesh) -> Option<[Block; 3]> {
        let quads = self.quads.alloc(mesh.greedy.len());
        let models = self.models.alloc(mesh.model_quads());
        let faces = self.faces.alloc(mesh.faces.len());
        match (quads, models, faces) {
            (Some(quads), Some(models), Some(faces)) => Some([quads, models, faces]),
            (quads, models, faces) => {
                if let Some(quads) = quads {
                    self.quads.free(quads);
                }
                if let Some(models) = models {
                    self.models.free(models);
                }
                if let Some(faces) = faces {
                    self.faces.free(faces);
                }
                None
            }
        }
    }

    fn place(
        &mut self,
        mesh: SectionMesh,
        slot: u32,
        drawn: &mut Messages<SectionDrawn>,
    ) -> Result<(), Box<SectionMesh>> {
        let mut first = 0usize;
        let mut ends = [0u32; DrawKind::COUNT];
        for ((bucket, draw), end) in self.buckets.iter().zip(&mesh.draws).zip(&mut ends) {
            let run = draw.group_count as usize;
            let Some(groups) = mesh.groups.get(first..first + run) else {
                return Err(Box::new(mesh));
            };
            *end = bucket.quads_end;
            for group in groups {
                let Some(next) = end.checked_add(group.quad_count) else {
                    return Err(Box::new(mesh));
                };
                *end = next;
            }
            first += run;
        }

        let Some([quads, models, faces]) = self.reserve(&mesh) else {
            return Err(Box::new(mesh));
        };

        let mut placed = mesh.groups;
        let mut rest = placed.as_mut_slice();
        let mut ranges = [(0u32, 0u32); DrawKind::COUNT];
        let draws = mesh.draws.iter().zip(&mut ranges);
        for (((bucket, kind), end), (draw, range)) in self
            .buckets
            .iter_mut()
            .zip(DrawKind::ALL)
            .zip(ends)
            .zip(draws)
        {
            let Some((run, tail)) = rest.split_at_mut_checked(draw.group_count as usize) else {
                break;
            };
            rest = tail;
            let base = match kind.format {
                QuadFormat::Greedy => quads.offset,
                QuadFormat::Model => models.offset,
            } as u32;
            bucket.quads_end = end;
            for group in run.iter_mut() {
                group.quad_base += base;
            }
            if !run.is_empty() {
                let at = bucket.groups.len() as u32;
                let count = run.len() as u32;
                bucket.groups.extend_from_slice(run);
                *range = (at, count);
                bucket.touched.push((at, at + count));
                if kind.translucent() || bucket.groups.len() > bucket.block.capacity() {
                    bucket.rebuild = true;
                }
            }
        }

        let section = mesh.section;
        let slot = if placed.is_empty() {
            self.free_slots.push(slot);
            NO_SLOT
        } else {
            self.dirty = true;
            if let Some(owner) = self.owners.get_mut(slot as usize) {
                *owner = section;
            }
            self.geometry.push(Placement {
                quads: ((quads.offset * QUAD_WORDS * 4) as u64, mesh.greedy),
                vertices: ((models.offset * 4 * 3 * 4) as u64, mesh.models),
                faces: ((faces.offset * FACE_BYTES) as u64, mesh.faces),
                sections: (
                    (slot as usize * size_of::<SectionDesc>()) as u64,
                    vec![SectionDesc {
                        section,
                        scale: 1,
                        face_base: faces.offset as u32,
                    }],
                ),
                ..Placement::default()
            });
            slot
        };
        drawn.write(SectionDrawn::Laid {
            section,
            slot,
            connectivity: mesh.connectivity,
        });
        self.settle(
            section,
            Resident {
                quads,
                models,
                faces,
                slot,
                groups: ranges,
            },
        );
        Ok(())
    }

    fn settle(&mut self, section: [i32; 3], held: Resident) {
        let Some(replaced) = self.sections.settle(section, held) else {
            return;
        };
        if replaced.slot == NO_SLOT {
            self.free_room(&replaced);
        } else {
            self.doom(&replaced);
            self.replaced.push(replaced);
        }
    }

    fn touched_runs(&mut self) -> Vec<(u64, Vec<Group>)> {
        let mut runs = Vec::new();
        for bucket in &mut self.buckets {
            let capacity = bucket.block.capacity() as u32;
            let mut ranges = std::mem::take(&mut bucket.touched);
            ranges.sort_unstable();
            let mut merged: Vec<(u32, u32)> = Vec::new();
            for (first, end) in ranges.drain(..) {
                let end = end.min(capacity);
                if first >= end {
                    continue;
                }
                match merged.last_mut() {
                    Some(last) if first <= last.1 + RUN_GAP => last.1 = last.1.max(end),
                    _ => merged.push((first, end)),
                }
            }
            for (first, end) in merged {
                bucket.write(first, end, &mut runs);
            }
            bucket.touched = ranges;
        }
        runs
    }

    fn draws(&self) -> Vec<Draw> {
        self.buckets
            .iter()
            .zip(DrawKind::ALL)
            .map(|(bucket, kind)| Draw {
                kind,
                first_group: bucket.block.offset as u32,
                group_count: bucket.groups.len().min(bucket.block.capacity()) as u32,
                quad_count: bucket.quads_end,
            })
            .collect()
    }

    pub(crate) fn flush_to(&mut self, uploads: &Uploads, focus: &StreamFocus) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        let touched = self.touched_runs();
        if !touched.is_empty() {
            uploads.push(Upload::Geometry(Placement {
                groups: touched,
                ..Placement::default()
            }));
        }
        for placement in self.geometry.drain(..) {
            uploads.push(Upload::Geometry(placement));
        }
        self.rebuild_blocks(focus);
        uploads.push(Upload::Geometry(Placement {
            groups: self.touched_runs(),
            draws: Some(self.draws()),
            ..Placement::default()
        }));
        let mut replaced = std::mem::take(&mut self.replaced);
        for held in replaced.drain(..) {
            for (bucket, &(first, count)) in self.buckets.iter_mut().zip(&held.groups) {
                kill(bucket, first, count);
                bucket.touched.push((first, first + count));
            }
            self.free_room(&held);
            self.free_slots.push(held.slot);
        }
        self.replaced = replaced;
        let kills = self.touched_runs();
        if !kills.is_empty() {
            uploads.push(Upload::Geometry(Placement {
                groups: kills,
                ..Placement::default()
            }));
        }
        for block in self.retired_blocks.drain(..) {
            self.groups.free(block);
        }
    }

    fn land(
        &mut self,
        mesh: SectionMesh,
        slot: u32,
        focus: &StreamFocus,
        drawn: &mut Messages<SectionDrawn>,
        trace_at: Option<Instant>,
    ) {
        let at = mesh.section;
        let here = distance_from(focus.eye(), at);
        let mut pending = mesh;
        loop {
            let back = match self.place(pending, slot, drawn) {
                Ok(()) => {
                    self.placed(at);
                    if let Some(trace_at) = trace_at {
                        self.trace.push(TraceEvent::mark(
                            ColumnPos::new(at[0], at[2]),
                            ColumnStage::Meshed,
                            trace_at,
                        ));
                    }
                    return;
                }
                Err(back) => back,
            };
            pending = *back;
            if let Some(victim) = self.victim(here, focus) {
                self.evict(victim, drawn);
                self.sections.defer(victim);
            } else if let Some(own) = self.sections.take_resident(at) {
                self.release(at, own, drawn);
            } else {
                self.sections.defer(at);
                self.free_slots.push(slot);
                return;
            }
        }
    }

    fn rebuild_blocks(&mut self, focus: &StreamFocus) {
        for index in 0..DrawKind::COUNT {
            let Some(bucket) = self.buckets.get_mut(index) else {
                continue;
            };
            if !bucket.rebuild {
                continue;
            }
            let Some(block) = self.groups.alloc(bucket.live().max(MIN_BLOCK)) else {
                if !bucket.starved {
                    bucket.starved = true;
                    warn!(
                        draw = index,
                        live = bucket.live(),
                        held = self.groups.held(),
                        capacity = self.groups.capacity(),
                        "the group arena has no room to rebuild this draw bucket; it draws only what \
                         its block holds and the rest of its sections stay off the screen"
                    );
                }
                continue;
            };
            bucket.starved = false;
            self.retired_blocks
                .push(std::mem::replace(&mut bucket.block, block));
            for held in &mut self.replaced {
                if let Some(range) = held.groups.get_mut(index) {
                    let (first, count) = std::mem::take(range);
                    kill(bucket, first, count);
                }
            }
            self.pack_bucket(index, focus);
        }
    }

    fn pack_bucket(&mut self, index: usize, focus: &StreamFocus) {
        let camera = IVec3::from_array(focus.section());
        let Self {
            buckets,
            owners,
            sections,
            ..
        } = self;
        let Some(bucket) = buckets.get_mut(index) else {
            return;
        };
        let live = bucket.live();
        let mut packed: Vec<Group> = std::mem::take(&mut bucket.groups)
            .into_iter()
            .filter(|group| group.quad_count != 0)
            .collect();
        if blended(index) {
            packed.sort_by_key(|group| {
                let at = owners
                    .get(group.section as usize)
                    .map_or(camera, |owner| IVec3::from_array(*owner));
                let distance = (at - camera).as_i64vec3().length_squared();
                (std::cmp::Reverse(distance), at.to_array())
            });
        }
        let mut quads = 0u32;
        let mut last_slot = NO_SLOT;
        for (at, group) in packed.iter_mut().enumerate() {
            if let Some(range) = owners
                .get(group.section as usize)
                .and_then(|owner| sections.resident_mut(*owner))
                .and_then(|resident| resident.groups.get_mut(index))
            {
                if group.section != last_slot {
                    *range = (at as u32, 0);
                }
                range.1 += 1;
            }
            last_slot = group.section;
            quads = quads.saturating_add(group.quad_count);
        }
        bucket.groups = packed;
        bucket.quads_end = quads;
        bucket.dead = 0;
        bucket.dead_quads = 0;
        bucket.touched.clear();
        bucket.touched.push((0, live as u32));
        bucket.rebuild = false;
    }
}

impl DrawBucket {
    fn new() -> Self {
        Self {
            groups: Vec::new(),
            block: Block::EMPTY,
            quads_end: 0,
            dead: 0,
            dead_quads: 0,
            touched: Vec::new(),
            rebuild: false,
            starved: false,
        }
    }

    fn live(&self) -> usize {
        self.groups.len() - self.dead
    }

    fn write(&self, first: u32, end: u32, runs: &mut Vec<(u64, Vec<Group>)>) {
        let Some(records) = self.groups.get(first as usize..end as usize) else {
            return;
        };
        let offset = (self.block.offset + first as usize) * size_of::<Group>();
        runs.push((offset as u64, records.to_vec()));
    }
}

fn kill(bucket: &mut DrawBucket, first: u32, count: u32) {
    if let Some(groups) = bucket
        .groups
        .get_mut(first as usize..first as usize + count as usize)
    {
        for group in groups {
            group.quad_count = 0;
        }
    }
}

const RUN_GAP: u32 = 64;
const MIN_BLOCK: usize = 256;

fn blended(index: usize) -> bool {
    DrawKind::from_index(index).is_some_and(DrawKind::translucent)
}

fn worth_evicting(resident: f32, candidate: f32) -> bool {
    resident > candidate + HYSTERESIS
}

fn heap_key(camera_section: [i32; 3], section: [i32; 3]) -> u32 {
    let middle = (Vec3::from_array(camera_section.map(|n| n as f32)) + 0.5) * SECTION_SIZE as f32;
    distance_from(middle, section).to_bits()
}

fn distance_from(camera: Vec3, section: [i32; 3]) -> f32 {
    let min = Vec3::from_array(section.map(|n| (n * SECTION_SIZE as i32) as f32));
    let max = min + Vec3::splat(SECTION_SIZE as f32);
    (camera.clamp(min, max) - camera).length()
}

type Landed = ([i32; 3], u32, (SectionMesh, Scratch));

pub struct Status {
    pub columns: usize,
    pub sections: usize,
    pub sections_total: usize,
    pub evicted: usize,
    pub quads: f32,
    pub models: f32,
    pub faces: f32,
    pub groups: f32,
    pub queued: usize,
    pub meshing: usize,
    pub uploads_waiting: usize,
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use bevy::platform::collections::HashMap;
    use bevy::tasks::AsyncComputeTaskPool;
    use mcrs_minecraft_block::definition::Blocks;

    use super::*;
    use crate::cave::CaveCull;
    use crate::stream::{MeshPacing, StreamPlugin, refocus};
    use mcrs_minecraft_chunk::PalettedContainer;
    use mcrs_minecraft_mesh_format::SectionDraw;
    use mcrs_minecraft_render_sprites::SpriteBudget;

    pub(crate) const TINT_SIZE: [std::num::NonZero<u32>; 2] =
        [std::num::NonZero::new(512).unwrap(); 2];

    pub(crate) const HYSTERESIS: f32 = super::HYSTERESIS;

    pub(crate) fn budget() -> Budget {
        Budget {
            quads: 1 << 12,
            models: 1 << 12,
            faces: 1 << 16,
            groups: 1 << 12,
            sections: 1 << 8,
            upload_time: Duration::ZERO,
            sprites: SpriteBudget {
                tint_size: TINT_SIZE,
                upload: 0,
            },
        }
    }

    fn loader() -> Loader {
        Loader::new(&budget())
    }

    fn adopt(loader: &mut Loader, store: &mut ColumnStore, drawn: &mut Messages<SectionDrawn>) {
        let mut catalog = BlockCatalog::new();
        let mut tints = ColumnTints::new(TINT_SIZE);
        let mut changes = Vec::new();
        store.drain_changes(&mut changes);
        catalog.cover(&mcrs_minecraft_registry_fixtures::test_corpus().0.0);
        loader.adopt(
            &changes,
            store,
            &mut catalog,
            &mut tints,
            &StreamFocus::default(),
            drawn,
        );
    }

    fn one_greedy_group(section: [i32; 3], slot: u32, quads: u32) -> SectionMesh {
        let mut draws = [SectionDraw::default(); DrawKind::COUNT];
        draws[0] = SectionDraw {
            group_count: 1,
            quad_count: quads,
        };
        SectionMesh {
            section,
            greedy: vec![[0; QUAD_WORDS]; quads as usize],
            faces: vec![[0; mcrs_minecraft_mesh_format::pack::FACE_WORDS]; 4],
            models: Vec::new(),
            groups: vec![Group {
                quad_base: 0,
                quad_count: quads,
                section: slot,
                face: 0,
                bounds: 0,
            }],
            draws,
            connectivity: mcrs_minecraft_mesh::OPEN,
        }
    }

    #[test]
    fn two_sections_at_a_threshold_cannot_take_each_others_room() {
        let (near, far) = (100.0, 100.0 + HYSTERESIS + 1.0);
        assert!(
            worth_evicting(far, near),
            "the far one gives way to the near one"
        );
        assert!(!worth_evicting(near, far), "and never the other way round");

        for other in [100.0, 100.5, 100.0 + HYSTERESIS] {
            assert!(!worth_evicting(other, near));
            assert!(!worth_evicting(near, other));
        }
    }

    #[test]
    fn one_draw_a_bucket_covers_every_section_placed_in_it() {
        let mut loader = loader();
        let mut drawn = Messages::<SectionDrawn>::default();
        let mut gpu = Gpu::default();

        for (slot, (at, quads)) in [([0, 0, 0], 3), ([1, 0, 0], 5)].into_iter().enumerate() {
            loader
                .place(
                    one_greedy_group(at, slot as u32, quads),
                    slot as u32,
                    &mut drawn,
                )
                .unwrap_or_else(|_| panic!("the arena has room"));
        }
        gpu.flush(&mut loader, |_| {});
        assert_eq!(
            gpu.draws.len(),
            DrawKind::COUNT,
            "one draw a bucket, however many sections"
        );
        assert_eq!(gpu.draws[0].quad_count, 8);
        assert_eq!(
            gpu.drawn().iter().map(|g| g.quad_count).collect::<Vec<_>>(),
            [3, 5],
            "the blend order of a bucket runs across the sections in it"
        );

        loader.evict([0, 0, 0], &mut drawn);
        gpu.flush(&mut loader, |_| {});
        assert_eq!(gpu.draws[0].group_count, 1);
        assert_eq!(gpu.draws[0].quad_count, 5);
        assert_eq!(
            gpu.drawn().iter().map(|g| g.quad_count).collect::<Vec<_>>(),
            [5],
            "what the evicted section held is given back, not left as a hole"
        );
    }

    fn flushed(loader: &mut Loader, focus: &StreamFocus) -> Vec<Placement> {
        let uploads = Uploads::default();
        loader.flush_to(&uploads, focus);
        std::iter::from_fn(|| uploads.pop())
            .filter_map(|upload| match upload {
                Upload::Geometry(placement) => Some(placement),
                _ => None,
            })
            .collect()
    }

    #[derive(Default)]
    struct Gpu {
        quads: HashMap<u64, [i32; 3]>,
        slots: HashMap<u32, [i32; 3]>,
        groups: HashMap<u64, Group>,
        draws: Vec<Draw>,
    }

    impl Gpu {
        fn flush(&mut self, loader: &mut Loader, mut check: impl FnMut(&Self)) {
            for placement in flushed(loader, &StreamFocus::default()) {
                if let Some(desc) = placement.sections.1.first() {
                    let first = placement.quads.0 / (QUAD_WORDS * 4) as u64;
                    for quad in first..first + placement.quads.1.len() as u64 {
                        self.quads.insert(quad, desc.section);
                        self.check(&mut check);
                    }
                    let slot = placement.sections.0 / size_of::<SectionDesc>() as u64;
                    self.slots.insert(slot as u32, desc.section);
                    self.check(&mut check);
                }
                for (offset, records) in placement.groups {
                    let first = offset / size_of::<Group>() as u64;
                    for (at, record) in (first..).zip(records) {
                        self.land_record(at, record, &mut check);
                    }
                }
                if let Some(draws) = placement.draws {
                    self.draws = draws;
                    self.check(&mut check);
                }
            }
        }

        fn land_record(&mut self, at: u64, record: Group, check: &mut impl FnMut(&Self)) {
            for word in 0..5 {
                let held = self.groups.entry(at).or_default();
                match word {
                    0 => held.quad_base = record.quad_base,
                    1 => held.quad_count = record.quad_count,
                    2 => held.section = record.section,
                    3 => held.face = record.face,
                    _ => held.bounds = record.bounds,
                }
                self.check(check);
            }
        }

        fn check(&self, check: &mut impl FnMut(&Self)) {
            for group in self.drawn() {
                let section = self.slots.get(&group.section);
                for quad in group.quad_base..group.quad_base + group.quad_count {
                    assert_eq!(
                        self.quads.get(&u64::from(quad)),
                        section,
                        "a drawn record reads only quads the mesh of its own section wrote"
                    );
                }
            }
            check(self);
        }

        fn drawn(&self) -> Vec<Group> {
            let Some(greedy) = self.draws.first() else {
                return Vec::new();
            };
            (greedy.first_group..greedy.first_group + greedy.group_count)
                .filter_map(|index| self.groups.get(&u64::from(index)).copied())
                .filter(|group| group.quad_count != 0)
                .collect()
        }

        fn drawn_sections(&self) -> Vec<[i32; 3]> {
            self.drawn()
                .iter()
                .filter_map(|group| self.slots.get(&group.section).copied())
                .collect()
        }
    }

    fn blended_sections(loader: &Loader, bucket: usize) -> Vec<[i32; 3]> {
        loader.buckets[bucket]
            .groups
            .iter()
            .filter(|group| group.quad_count != 0)
            .map(|group| loader.owners[group.section as usize])
            .collect()
    }

    #[test]
    fn blended_records_run_from_the_farthest_section_whatever_order_they_landed_in() {
        let blended_bucket = (0..DrawKind::COUNT).find(|&index| blended(index)).unwrap();
        let mut loader = loader();
        let mut drawn = Messages::<SectionDrawn>::default();
        let mut focus = refocus(&mut loader, StreamFocus::default(), Vec3::splat(8.0));

        let landed = [[1, 0, 0], [-3, 0, 0], [0, 0, 2], [3, 0, 0], [0, 1, 0]];
        for (slot, at) in landed.into_iter().enumerate() {
            let mut mesh = one_greedy_group(at, slot as u32, 1);
            mesh.draws.swap(0, blended_bucket);
            loader
                .place(mesh, slot as u32, &mut drawn)
                .unwrap_or_else(|_| panic!("the arena has room"));
        }
        flushed(&mut loader, &focus);
        assert_eq!(
            blended_sections(&loader, blended_bucket),
            [[-3, 0, 0], [3, 0, 0], [0, 0, 2], [0, 1, 0], [1, 0, 0]],
            "farthest first, and a tie in distance goes by position"
        );

        focus = refocus(&mut loader, focus, Vec3::new(4.0 * 16.0 + 8.0, 8.0, 8.0));
        flushed(&mut loader, &focus);
        assert_eq!(
            blended_sections(&loader, blended_bucket),
            [[-3, 0, 0], [0, 0, 2], [0, 1, 0], [1, 0, 0], [3, 0, 0]],
            "a camera in another section orders them again"
        );

        loader.evict([0, 1, 0], &mut drawn);
        flushed(&mut loader, &focus);
        assert_eq!(
            blended_sections(&loader, blended_bucket),
            [[-3, 0, 0], [0, 0, 2], [1, 0, 0], [3, 0, 0]],
            "an evicted section takes its own records with it and nobody else's"
        );
    }

    fn greedy_groups(section: [i32; 3], slot: u32, counts: [u32; 3]) -> SectionMesh {
        let mut draws = [SectionDraw::default(); DrawKind::COUNT];
        for (index, count) in counts.iter().enumerate() {
            draws[index * 2] = SectionDraw {
                group_count: *count,
                quad_count: *count,
            };
        }
        let total = counts.iter().sum::<u32>();
        SectionMesh {
            section,
            greedy: vec![[0; QUAD_WORDS]; total as usize],
            faces: vec![[0; mcrs_minecraft_mesh_format::pack::FACE_WORDS]; 4],
            models: Vec::new(),
            groups: (0..total)
                .map(|quad| Group {
                    quad_base: quad,
                    quad_count: 1,
                    section: slot,
                    face: 0,
                    bounds: 0,
                })
                .collect(),
            draws,
            connectivity: mcrs_minecraft_mesh::OPEN,
        }
    }

    #[test]
    fn buckets_growing_together_reach_every_record_the_arena_has_room_for() {
        let mut loader = Loader::new(&Budget {
            quads: 1 << 12,
            models: 1 << 12,
            faces: 1 << 14,
            groups: 1 << 13,
            sections: 1 << 10,
            upload_time: Duration::ZERO,
            sprites: SpriteBudget {
                tint_size: TINT_SIZE,
                upload: 0,
            },
        });
        let mut drawn = Messages::<SectionDrawn>::default();

        let counts = [1u32, 3, 2];
        let placed = 342u32;
        let mut draws = Vec::new();
        for index in 0..placed {
            loader
                .place(
                    greedy_groups([index as i32, 0, 0], index, counts),
                    index,
                    &mut drawn,
                )
                .unwrap_or_else(|_| panic!("the arena has room"));
            draws = flushed(&mut loader, &StreamFocus::default())
                .into_iter()
                .find_map(|placement| placement.draws)
                .expect("a flush hands over the whole draw list");
        }

        assert_eq!(
            [
                draws[0].group_count,
                draws[2].group_count,
                draws[4].group_count
            ],
            counts.map(|count| count * placed),
            "every record placed is one the draw reaches"
        );
    }

    #[test]
    fn the_queue_serves_the_nearest_section_first_wherever_the_camera_has_gone() {
        let mut sections = Sections::default();
        let camera = [0, 0, 0];
        for at in [[40, 0, 0], [3, 0, 0], [12, 0, 0], [-7, 0, 0]] {
            sections.enqueue(at, camera);
        }
        sections.dequeue([3, 0, 0]);
        assert_eq!(sections.pop_nearest(camera), Some([-7, 0, 0]));
        assert_eq!(
            sections.pop_nearest([36, 0, 0]),
            Some([40, 0, 0]),
            "the camera moved past the step, so the order follows it"
        );
        assert_eq!(sections.pop_nearest([36, 0, 0]), Some([12, 0, 0]));
        assert_eq!(sections.pop_nearest([36, 0, 0]), None);
        assert_eq!(sections.queued(), 0);
    }

    #[test]
    fn a_section_waiting_for_room_is_queued_again_but_one_being_meshed_is_not() {
        let mut sections = Sections::default();
        let (waiting, meshing) = ([1, 0, 0], [2, 0, 0]);
        sections.defer(waiting);
        sections.start_meshing(meshing);

        sections.enqueue(meshing, [0; 3]);
        sections.requeue_deferred([0; 3]);
        assert_eq!(sections.work(waiting), Work::Queued);
        assert!(sections.is_meshing(meshing));
        assert_eq!(sections.queued(), 1);
        assert_eq!(sections.pop_nearest([0; 3]), Some(waiting));
        assert_eq!(sections.pop_nearest([0; 3]), None);
    }

    #[test]
    fn columns_the_server_takes_back_or_completes_reach_the_loader() {
        a_section_is_queued_when_the_last_of_its_neighbours_arrives_not_when_it_does();
        a_mesh_read_out_of_a_column_the_server_took_back_is_thrown_away();
        a_column_taken_back_before_it_is_adopted_leaves_the_section_count_where_it_was();
    }

    fn a_section_is_queued_when_the_last_of_its_neighbours_arrives_not_when_it_does() {
        let extent = ColumnLayout::new(0, 1).expect("a column extent");
        let stone = || stone_column(1);

        let mut loader = loader();
        let mut drawn = Messages::<SectionDrawn>::default();
        let mut store = ColumnStore::default();
        store.enter(extent);

        let mut order: Vec<ColumnPos> = (-1..=1)
            .flat_map(|x| (-1..=1).map(move |z| ColumnPos::new(x, z)))
            .collect();
        let last = order.pop().expect("nine columns");
        for pos in &order {
            store.insert(*pos, stone());
        }
        adopt(&mut loader, &mut store, &mut drawn);
        assert_eq!(
            loader.sections.queued(),
            0,
            "no column is surrounded yet, so nothing is meshable"
        );

        store.insert(last, stone());
        adopt(&mut loader, &mut store, &mut drawn);
        assert!(
            loader.sections.work([0, 0, 0]) == Work::Queued,
            "the centre column arrived first; only its last neighbour makes it meshable"
        );
        assert_ne!(
            last,
            ColumnPos::new(0, 0),
            "the arrival that unblocked the centre was a neighbour, not the centre itself"
        );

        assert_eq!(
            loader.take_wanted(8, &store, &StreamFocus::default()),
            vec![[0, 0, 0]]
        );
        assert!(
            loader
                .take_wanted(8, &store, &StreamFocus::default())
                .is_empty(),
            "a section handed out once is not handed out again"
        );
    }

    fn relit_fixture(meshes: usize) -> (Loader, ColumnStore) {
        use mcrs_minecraft_client_column::{Column, Section, StoredBlocks};
        use mcrs_minecraft_volume::ColumnLayout;

        let stone = mcrs_voxel::BlockStateId::checked(1, 2).expect("a state past air");
        let mut store = ColumnStore::default();
        store.enter(ColumnLayout::new(0, 1).expect("a column extent"));
        for x in -1..=1 {
            for z in -1..=1 {
                let section = Section {
                    biomes: PalettedContainer::Homogeneous(0),
                    blocks: Some(StoredBlocks {
                        cells: Box::new([stone; mcrs_minecraft_mesh_format::pack::SECTION_VOLUME]),
                        states: vec![stone],
                    }),
                };
                store.insert(ColumnPos::new(x, z), Column::unlit(0, vec![section]));
            }
        }
        let loader = Loader::new(&Budget {
            quads: 4 * meshes,
            models: 1 << 12,
            faces: 1 << 16,
            groups: 1 << 12,
            sections: 1 << 8,
            upload_time: Duration::ZERO,
            sprites: SpriteBudget {
                tint_size: TINT_SIZE,
                upload: 0,
            },
        });
        (loader, store)
    }

    fn land_mesh(loader: &mut Loader, at: [i32; 3], drawn: &mut Messages<SectionDrawn>) -> u32 {
        land_mesh_with_quads(loader, at, 3, drawn)
    }

    fn land_mesh_with_quads(
        loader: &mut Loader,
        at: [i32; 3],
        quads: u32,
        drawn: &mut Messages<SectionDrawn>,
    ) -> u32 {
        let slot = loader.take_slot().expect("a free slot");
        loader.sections.dequeue(at);
        loader.land(
            one_greedy_group(at, slot, quads),
            slot,
            &StreamFocus::default(),
            drawn,
            None,
        );
        slot
    }

    #[test]
    fn no_frame_draws_a_hole_or_foreign_quads_where_a_relit_section_is_replaced() {
        let (mut loader, mut store) = relit_fixture(4);
        let mut drawn = Messages::<SectionDrawn>::default();
        let mut gpu = Gpu::default();
        adopt(&mut loader, &mut store, &mut drawn);
        let (relit, far) = ([0, 0, 0], [40, 0, 0]);
        let mut slot = land_mesh(&mut loader, relit, &mut drawn);
        for at in [far, [1, 0, 0], [-1, 0, 0]] {
            land_mesh(&mut loader, at, &mut drawn);
        }
        gpu.flush(&mut loader, |_| {});

        for _ in 0..2 {
            loader.stale.insert(relit);
            loader.remesh_stale(&store, &StreamFocus::default(), &mut drawn);
            assert!(
                loader.sections.work(relit) == Work::Queued,
                "the section is meshed again"
            );
            let old = slot;
            slot = land_mesh(&mut loader, relit, &mut drawn);
            gpu.flush(&mut loader, |gpu| {
                assert!(
                    gpu.drawn_sections().contains(&relit),
                    "the relit section is drawn after every word that lands"
                );
            });
            assert_eq!(
                gpu.drawn_sections()
                    .iter()
                    .filter(|&&at| at == relit)
                    .count(),
                1,
                "the new mesh takes the place of the old one"
            );
            assert!(
                loader.free_slots.contains(&old),
                "and the old mesh gives its slot back"
            );
        }
        assert!(!gpu.drawn_sections().contains(&far));
        assert_eq!(
            loader.quads.held(),
            3 * 4,
            "the old mesh gives its room back"
        );
    }

    #[test]
    fn a_relit_section_in_a_full_arena_takes_the_room_of_the_mesh_it_replaces() {
        let (mut loader, mut store) = relit_fixture(1);
        let mut drawn = Messages::<SectionDrawn>::default();
        let mut gpu = Gpu::default();
        adopt(&mut loader, &mut store, &mut drawn);
        let relit = [0, 0, 0];
        land_mesh(&mut loader, relit, &mut drawn);
        gpu.flush(&mut loader, |_| {});

        loader.stale.insert(relit);
        loader.remesh_stale(&store, &StreamFocus::default(), &mut drawn);
        let new = land_mesh(&mut loader, relit, &mut drawn);
        gpu.flush(&mut loader, |_| {});
        assert_eq!(
            loader.sections.resident(relit).map(|held| held.slot),
            Some(new),
            "the new mesh is placed rather than left waiting for room nobody gives back"
        );
        assert_eq!(gpu.drawn_sections(), [relit]);
    }

    #[test]
    fn repeatedly_replacing_a_heavy_section_compacts_dead_quads() {
        let mut loader = loader();
        let mut drawn = Messages::<SectionDrawn>::default();
        let mut gpu = Gpu::default();

        for i in 0..20u32 {
            let slot = loader.take_slot().expect("a free slot");
            loader
                .place(
                    one_greedy_group([i as i32, 0, 0], slot, 1),
                    slot,
                    &mut drawn,
                )
                .unwrap_or_else(|_| panic!("the arena has room"));
        }
        let heavy = [100, 0, 0];
        let slot = loader.take_slot().expect("a free slot");
        loader
            .place(one_greedy_group(heavy, slot, 40), slot, &mut drawn)
            .unwrap_or_else(|_| panic!("the arena has room"));
        gpu.flush(&mut loader, |_| {});
        assert_eq!(gpu.draws[0].quad_count, 60);

        for expected in [100, 60, 100, 60] {
            land_mesh_with_quads(&mut loader, heavy, 40, &mut drawn);
            gpu.flush(&mut loader, |_| {});
            assert_eq!(gpu.draws[0].quad_count, expected);
        }
        assert_eq!(gpu.drawn_sections().len(), 21);
        assert!(gpu.drawn_sections().contains(&heavy));
    }

    fn a_mesh_read_out_of_a_column_the_server_took_back_is_thrown_away() {
        let stone = || stone_column(1);

        let mut loader = loader();
        let mut drawn = Messages::<SectionDrawn>::default();
        let mut store = ColumnStore::default();
        store.enter(ColumnLayout::new(0, 1).expect("a column extent"));
        for x in -1..=1 {
            for z in -1..=1 {
                store.insert(ColumnPos::new(x, z), stone());
            }
        }
        adopt(&mut loader, &mut store, &mut drawn);

        let centre = [0, 0, 0];
        let slot = loader.take_slot().expect("a free slot");
        loader.sections.dequeue(centre);
        loader.sections.start_meshing(centre);

        store.remove(ColumnPos::new(0, 0));
        adopt(&mut loader, &mut store, &mut drawn);
        assert!(
            loader.discard_orphan(centre, slot, &store, &StreamFocus::default()),
            "the mesh was read out of a column nobody holds any more"
        );
        assert!(
            loader.sections.resident(centre).is_none(),
            "so it is not drawn"
        );
        assert_eq!(loader.free_slots, vec![slot], "and its slot goes back");
        assert!(
            loader.sections.work(centre) != Work::Queued,
            "with the column gone there is nothing to mesh again"
        );

        loader.sections.start_meshing(centre);
        store.insert(ColumnPos::new(0, 0), stone());
        store.remove(ColumnPos::new(0, 0));
        store.insert(ColumnPos::new(0, 0), stone());
        adopt(&mut loader, &mut store, &mut drawn);
        assert!(
            loader.sections.work(centre) != Work::Queued,
            "the arrival cannot queue a section a task still holds"
        );
        assert!(loader.discard_orphan(centre, slot, &store, &StreamFocus::default()));
        assert!(
            loader.sections.work(centre) == Work::Queued,
            "the column is back, so the section is meshed again out of what it holds now"
        );
    }

    fn a_column_taken_back_before_it_is_adopted_leaves_the_section_count_where_it_was() {
        use mcrs_minecraft_client_column::{Column, Section, StoredBlocks};
        use mcrs_minecraft_volume::ColumnLayout;

        let mut loader = loader();
        let mut drawn = Messages::<SectionDrawn>::default();
        let mut store = ColumnStore::default();
        store.enter(ColumnLayout::new(0, 1).expect("a column extent"));

        let pos = ColumnPos::new(0, 0);
        store.insert(
            pos,
            Column::unlit(
                0,
                vec![Section {
                    biomes: PalettedContainer::Homogeneous(0),
                    blocks: Some(StoredBlocks {
                        cells: Box::new(
                            [mcrs_voxel::BlockStateId::checked(1, 2).expect("a state past air");
                                mcrs_minecraft_mesh_format::pack::SECTION_VOLUME],
                        ),
                        states: vec![
                            mcrs_voxel::BlockStateId::checked(1, 2).expect("a state past air"),
                        ],
                    }),
                }],
            ),
        );
        store.remove(pos);
        adopt(&mut loader, &mut store, &mut drawn);

        assert_eq!(
            loader.sections_total, 0,
            "a column the server took back before the frame that adopts it counts for as much \
             on the way out as it did on the way in"
        );
    }

    #[test]
    fn a_column_wraps_into_the_tint_window_wherever_it_is() {
        let tints = ColumnTints::new(TINT_SIZE);
        assert_eq!(tints.corner(ColumnPos::new(0, 0)), [0, 0]);
        assert_eq!(tints.corner(ColumnPos::new(31, 1)), [496, 16]);
        assert_eq!(tints.corner(ColumnPos::new(32, 0)), [0, 0]);
        assert_eq!(tints.corner(ColumnPos::new(-1, -33)), [496, 496]);
        assert_eq!(tints.corner(ColumnPos::new(1_000_000, 0)), [0, 0]);
    }

    #[test]
    fn a_column_that_arrives_before_the_camera_is_kept_for_the_mesher() {
        let mut app = App::new();
        app.add_plugins(StreamPlugin::new(
            Arc::new(budget()),
            Uploads::default(),
            MeshPacing {
                per_frame: 1,
                in_flight: 1,
            },
        ))
        .init_resource::<ColumnStore>()
        .insert_resource(Blocks(Arc::clone(
            &mcrs_minecraft_registry_fixtures::test_corpus().0.0,
        )))
        .add_message::<ColumnChange>()
        .add_message::<mcrs_minecraft_client_connection::ConnectionEnded>();
        let pos = ColumnPos::new(2, 3);
        app.world_mut().write_message(ColumnChange::Arrived(
            pos,
            Arc::new(mcrs_minecraft_client_column::Column::unlit(0, Vec::new())),
        ));
        for _ in 0..3 {
            app.update();
        }
        app.world_mut()
            .spawn((Camera3d::default(), GlobalTransform::default()));
        app.update();

        assert_eq!(app.world().resource::<Loader>().columns, 1);

        app.world_mut().resource_mut::<ColumnTints>().clear();
        app.world_mut()
            .write_message(ColumnChange::Filled(SectionPos::new(2, 0, 3)));
        app.update();
        assert!(
            !app.world().resource::<ColumnTints>().idle(),
            "a section that fills can raise the top of its column, so the column is tinted again"
        );
    }

    #[test]
    fn a_section_the_loader_lays_and_evicts_reaches_the_cave() {
        let mut app = App::new();
        app.add_plugins(StreamPlugin::new(
            Arc::new(budget()),
            Uploads::default(),
            MeshPacing {
                per_frame: 1,
                in_flight: 1,
            },
        ))
        .insert_resource(CaveCull::new(1 << 8, true))
        .add_message::<mcrs_minecraft_client_connection::ConnectionEnded>();
        let at = [1, 0, 1];
        let draw = |app: &mut App, step: fn(&mut Loader, &mut Messages<SectionDrawn>)| {
            app.world_mut()
                .resource_scope(|world, mut loader: Mut<Loader>| {
                    step(
                        &mut loader,
                        &mut world.resource_mut::<Messages<SectionDrawn>>(),
                    );
                });
            app.update();
            app.world_mut().resource_mut::<CaveCull>().walked_slot(at)
        };

        let laid = draw(&mut app, |loader, drawn| {
            loader
                .place(one_greedy_group([1, 0, 1], 5, 1), 5, drawn)
                .unwrap_or_else(|_| panic!("the arena has room"));
        });
        assert_eq!(laid, Some(5), "the cave lays the section the loader placed");

        let forgotten = draw(&mut app, |loader, drawn| loader.evict([1, 0, 1], drawn));
        assert_eq!(
            forgotten,
            Some(NO_SLOT),
            "and forgets it when the loader evicts it"
        );
    }

    pub(crate) fn stone_column(sections: u32) -> mcrs_minecraft_client_column::Column {
        use mcrs_minecraft_client_column::{Column, Section, StoredBlocks};

        let stone = mcrs_voxel::BlockStateId::checked(1, 2).expect("a state past air");
        let section = || Section {
            biomes: PalettedContainer::Homogeneous(0),
            blocks: Some(StoredBlocks {
                cells: Box::new([stone; mcrs_minecraft_mesh_format::pack::SECTION_VOLUME]),
                states: vec![stone],
            }),
        };
        Column::unlit(0, (0..sections).map(|_| section()).collect())
    }

    pub(crate) fn start_mesh(app: &mut App, at: [i32; 3]) -> u32 {
        let mut loader = app.world_mut().resource_mut::<Loader>();
        let slot = loader.take_slot().expect("a free slot");
        loader.sections.start_meshing(at);
        let mesh = one_greedy_group(at, slot, 3);
        let task = AsyncComputeTaskPool::get().spawn(async move { (mesh, Scratch::default()) });
        loader.meshing.push((at, slot, task));
        slot
    }

    pub(crate) fn finish_meshes(app: &App) {
        let loader = app.world().resource::<Loader>();
        while !loader.meshing.iter().all(|(_, _, task)| task.is_finished()) {
            std::thread::yield_now();
        }
    }

    pub(crate) fn resident(app: &App, at: [i32; 3]) -> bool {
        app.world()
            .resource::<Loader>()
            .sections
            .resident(at)
            .is_some()
    }

    pub(crate) fn waits_for_room(app: &App, at: [i32; 3]) -> bool {
        app.world().resource::<Loader>().sections.work(at) == Work::Deferred
    }

    mod exhaustive {
        use super::*;

        #[test]
        fn a_bucket_the_arena_cannot_rebuild_beside_its_block_stops_sending_itself_again() {
            let mut loader = Loader::new(&Budget {
                quads: 1 << 13,
                models: 1 << 12,
                faces: 1 << 16,
                groups: 1 << 12,
                sections: 1 << 13,
                upload_time: Duration::ZERO,
                sprites: SpriteBudget {
                    tint_size: TINT_SIZE,
                    upload: 0,
                },
            });
            let mut drawn = Messages::<SectionDrawn>::default();

            let mut last = Vec::new();
            for index in 0..3000u32 {
                loader
                    .place(
                        one_greedy_group([index as i32, 0, 0], index, 1),
                        index,
                        &mut drawn,
                    )
                    .unwrap_or_else(|_| panic!("the arena has room"));
                last = flushed(&mut loader, &StreamFocus::default());
            }

            let draws = last
                .iter()
                .find_map(|placement| placement.draws.as_ref())
                .expect("a flush hands over the whole draw list");
            assert_eq!(
                draws[0].group_count,
                1 << 11,
                "a bucket past what the arena can give it draws what its block holds"
            );
            assert!(
                last.iter().all(|placement| placement.groups.is_empty()),
                "and stops packing and sending itself again for the room that is not coming"
            );
        }
    }
}
