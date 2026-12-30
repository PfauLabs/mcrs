use std::mem;
use std::ops::Range;

use bevy_ecs::entity::Entity;
use bytes::BytesMut;
use mcrs_engine_tile_delta::{RowBatch, RowTable};
use mcrs_minecraft_engine_bus::BatchNumber;
use mcrs_minecraft_engine_connection::ConnectionBuffers;
use mcrs_minecraft_network::TransformLoan;
use mcrs_minecraft_numeric::scratch_capacity;
use mcrs_minecraft_protocol::frame::{FrameTransform, Subjects, TransformFault};
use mcrs_minecraft_protocol_translation::{SharedForm, Transform};

type Tally = <Transform as FrameTransform>::Tally;

const MAX_CHANGES: usize = 64;

const MAX_LENDERS: usize = 16;

const MIN_PART_ROWS: usize = 64;

#[derive(Debug, Default)]
pub struct CrowdBatches {
    next: u64,
    held: Vec<HeldBatch>,
}

#[derive(Debug)]
struct HeldBatch {
    number: BatchNumber,
    batch: RowBatch,
    is_named: bool,
}

impl CrowdBatches {
    pub fn hold(&mut self, batch: RowBatch) -> BatchNumber {
        let number = BatchNumber(self.next);
        self.next = self.next.wrapping_add(1);
        self.held.push(HeldBatch {
            number,
            batch,
            is_named: false,
        });
        number
    }

    #[must_use]
    pub fn get(&self, number: BatchNumber) -> Option<&RowBatch> {
        let place = self.place(number)?;
        self.held.get(place).map(|held| &held.batch)
    }

    fn place(&self, number: BatchNumber) -> Option<usize> {
        self.held
            .binary_search_by_key(&number, |held| held.number)
            .ok()
    }

    pub(crate) fn name(&mut self, number: BatchNumber) {
        let place = self.place(number);
        if let Some(held) = place.and_then(|place| self.held.get_mut(place)) {
            held.is_named = true;
        }
    }

    pub(crate) fn release_unnamed(&mut self) {
        self.held.retain_mut(|held| mem::take(&mut held.is_named));
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    pub(crate) fn release(&mut self) {
        self.held.clear();
    }
}

#[derive(Default)]
pub(crate) struct RowDemands(Vec<RowDemand>);

pub(crate) struct RowDemand {
    pub(crate) batch: BatchNumber,
    pub(crate) form: SharedForm,
    pub(crate) picks: usize,
    pub(crate) lenders: Lenders,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Lenders([Option<Entity>; MAX_LENDERS]);

impl Lenders {
    pub(crate) fn one(lender: Entity) -> Self {
        let mut lenders = Self::default();
        lenders.add(lender);
        lenders
    }

    fn add(&mut self, new: Entity) {
        let is_place = |place: &&mut Option<Entity>| place.is_none_or(|known| known == new);
        if let Some(place) = self.0.iter_mut().find(is_place) {
            *place = Some(new);
        }
    }

    fn add_all(&mut self, others: &Self) {
        others.iter().for_each(|lender| self.add(lender));
    }

    fn iter(&self) -> impl Iterator<Item = Entity> {
        self.0.iter().copied().map_while(|lender| lender)
    }
}

impl RowDemands {
    pub(crate) fn add(&mut self, new: RowDemand) {
        let is_same = |known: &&mut RowDemand| known.batch == new.batch && known.form == new.form;
        match self.0.iter_mut().find(is_same) {
            Some(known) => {
                known.picks = known.picks.saturating_add(new.picks);
                known.lenders.add_all(&new.lenders);
            }
            None => self.0.push(new),
        }
    }
}

#[derive(Default)]
pub(crate) struct RowForms {
    demands: RowDemands,
    forms: Vec<RowForm>,
}

impl RowForms {
    pub(crate) fn count(&mut self, demands: &mut RowDemands) {
        for demand in demands.0.drain(..) {
            self.demands.add(demand);
        }
    }

    pub(crate) fn plan(&mut self, batches: &CrowdBatches, lanes: usize) -> usize {
        for form in &mut self.forms {
            form.end_dispatch(batches);
        }
        let mut wanted_rows = 0usize;
        let mut demands = mem::take(&mut self.demands);
        for demand in demands.0.drain(..) {
            let rows = batches
                .get(demand.batch)
                .map_or(0, |batch| batch.table.rows().len());
            if rows == 0 || demand.picks < rows || self.find(&demand.form, demand.batch).is_some() {
                continue;
            }
            let known = self.forms.iter().position(|form| form.form == demand.form);
            let index = known.unwrap_or(self.forms.len());
            if known.is_none() {
                self.forms.push(RowForm::new(demand.form));
            }
            if let Some(form) = self.forms.get_mut(index) {
                form.want(demand.batch, rows, &demand.lenders);
                wanted_rows = wanted_rows.saturating_add(rows);
            }
        }
        self.demands = demands;
        let used = (wanted_rows / MIN_PART_ROWS).clamp(1, lanes.max(1));
        let rows_of_part = (wanted_rows / used).saturating_add(1);
        for form in &mut self.forms {
            form.cut(rows_of_part);
        }
        used
    }

    pub(crate) fn release_spare(&mut self) {
        for part in self.forms.iter_mut().flat_map(|form| &mut form.parts) {
            part.buffers.release_spare(scratch_capacity);
        }
    }

    pub(crate) fn loans(&mut self) -> impl Iterator<Item = &mut TransformLoan<Transform>> {
        self.parts().filter_map(|part| part.loan.as_mut())
    }

    pub(crate) fn parts(&mut self) -> impl Iterator<Item = &mut RowPart> {
        let parts = self.forms.iter_mut().flat_map(|form| &mut form.parts);
        parts.filter(|part| part.loan.is_some())
    }

    pub(crate) fn wanted(&mut self) -> impl Iterator<Item = &mut RowForm> {
        self.forms.iter_mut().filter(|form| form.rows > 0)
    }

    pub(crate) fn find(&self, form: &SharedForm, batch: BatchNumber) -> Option<&MadeRows> {
        let form = self.forms.iter().find(|made| made.form == *form)?;
        let mut made = form.made.iter().chain(&form.kept);
        made.find(|made| made.batch == Some(batch))
    }
}

pub(crate) struct RowForm {
    form: SharedForm,
    rows: usize,
    lenders: Lenders,
    made: Vec<MadeRows>,
    kept: Vec<MadeRows>,
    parts: Vec<RowPart>,
}

impl RowForm {
    fn new(form: SharedForm) -> Self {
        Self {
            form,
            rows: 0,
            lenders: Lenders::default(),
            made: Vec::new(),
            kept: Vec::new(),
            parts: Vec::new(),
        }
    }

    fn end_dispatch(&mut self, batches: &CrowdBatches) {
        self.rows = 0;
        self.lenders = Lenders::default();
        let is_held =
            |made: &MadeRows| made.batch.is_some_and(|batch| batches.get(batch).is_some());
        self.kept.retain(is_held);
        for made in &mut self.made {
            if is_held(made) {
                self.kept.push(mem::take(made));
            }
            made.clear();
        }
        for part in &mut self.parts {
            part.loan = None;
        }
    }

    fn want(&mut self, batch: BatchNumber, rows: usize, lenders: &Lenders) {
        self.rows = self.rows.saturating_add(rows);
        self.lenders.add_all(lenders);
        match self.made.iter_mut().find(|made| made.batch.is_none()) {
            Some(spare) => spare.batch = Some(batch),
            None => self.made.push(MadeRows {
                batch: Some(batch),
                ..MadeRows::default()
            }),
        }
    }

    fn cut(&mut self, rows_of_part: usize) {
        if self.rows == 0 {
            return;
        }
        let wanted = (self.rows / rows_of_part).saturating_add(1);
        let count = self.lenders.iter().take(wanted).count();
        if self.parts.len() < count {
            let form = self.form;
            self.parts.resize_with(count, || RowPart::new(form));
        }
        let lenders = self.lenders.iter().take(count).enumerate();
        for (part, (index, lender)) in self.parts.iter_mut().zip(lenders) {
            part.loan = Some(TransformLoan::of(lender.to_bits()));
            part.index = index;
            part.count = count;
            part.made.resize_with(self.made.len(), MadeRows::default);
            for (made, wanted) in part.made.iter_mut().zip(&self.made) {
                made.clear();
                made.batch = wanted.batch;
            }
        }
    }

    pub(crate) fn join(&mut self) {
        let mut parts = self.parts.iter_mut().filter(|part| part.loan.is_some());
        if let Some(first) = parts.next() {
            mem::swap(&mut self.made, &mut first.made);
        }
        for part in parts {
            for (made, part) in self.made.iter_mut().zip(&part.made) {
                if made.batch.is_some() && !made.append(part) {
                    made.clear();
                }
            }
        }
    }
}

pub(crate) struct RowPart {
    form: SharedForm,
    loan: Option<TransformLoan<Transform>>,
    index: usize,
    count: usize,
    buffers: ConnectionBuffers,
    made: Vec<MadeRows>,
}

impl RowPart {
    fn new(form: SharedForm) -> Self {
        Self {
            form,
            loan: None,
            index: 0,
            count: 1,
            buffers: ConnectionBuffers::default(),
            made: Vec::new(),
        }
    }

    pub(crate) fn run(&mut self, batches: &CrowdBatches) {
        let Some(loan) = &mut self.loan else {
            return;
        };
        let transform = loan.transform();
        let is_shared = transform.records_form().as_ref() == Some(&self.form);
        let (index, count) = (self.index, self.count.max(1));
        for made in &mut self.made {
            let source = made.batch.and_then(|batch| batches.get(batch));
            let is_made = source.is_some_and(|source| {
                let rows = source.table.rows().len();
                let bound = |part: usize| rows.saturating_mul(part) / count;
                let rows = bound(index)..bound(index.saturating_add(1));
                is_shared && made.translate(&source.table, rows, transform, &mut self.buffers)
            });
            if !is_made {
                made.clear();
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct MadeRows {
    batch: Option<BatchNumber>,
    table: RowTable,
    marks: Vec<Option<u8>>,
    changes: Vec<Tally>,
}

impl MadeRows {
    fn clear(&mut self) {
        self.batch = None;
        self.table.clear();
        self.marks.clear();
        self.changes.clear();
    }

    fn translate(
        &mut self,
        source: &RowTable,
        rows: Range<usize>,
        transform: &mut Transform,
        buffers: &mut ConnectionBuffers,
    ) -> bool {
        let before = transform.tally();
        for row in source.rows().skip(rows.start).take(rows.len()) {
            let mut is_shared = transform.shares_records(row, Subjects::Players);
            let pushed = self.table.push(|out| {
                is_shared = is_shared
                    && buffers
                        .translate_row(transform, row, Subjects::Players, out)
                        .is_ok();
            });
            let change = transform.tally_since(&before);
            transform.set_tally(&before);
            if pushed.is_none() {
                return false;
            }
            let mark = if is_shared { self.mark(change) } else { None };
            self.marks.push(mark);
        }
        true
    }

    fn append(&mut self, part: &Self) -> bool {
        if part.batch != self.batch {
            return false;
        }
        let mut marks = [None; MAX_CHANGES];
        for (mark, &change) in marks.iter_mut().zip(&part.changes) {
            *mark = self.mark(change);
        }
        for (row, &mark) in part.table.rows().zip(&part.marks) {
            if self.table.push(|out| out.extend_from_slice(row)).is_none() {
                return false;
            }
            let mark = mark.and_then(|mark| marks.get(usize::from(mark)).copied().flatten());
            self.marks.push(mark);
        }
        true
    }

    fn mark(&mut self, change: Tally) -> Option<u8> {
        let known = self.changes.iter().position(|known| *known == change);
        let index = known.unwrap_or(self.changes.len());
        if known.is_none() {
            if index >= MAX_CHANGES {
                return None;
            }
            self.changes.push(change);
        }
        u8::try_from(index).ok()
    }

    pub(crate) fn picked_bytes(&self, source: &RowTable, picks: &[u32]) -> usize {
        let ranges = picks.iter().filter_map(|&pick| {
            let is_marked = self.marks.get(pick as usize).copied().flatten().is_some();
            let table = if is_marked { &self.table } else { source };
            table.range(pick)
        });
        ranges.map(|range| range.len()).sum()
    }

    fn write_picks(
        &self,
        source: &RowTable,
        picks: &[u32],
        transform: &mut Transform,
        buffers: &mut ConnectionBuffers,
        out: &mut BytesMut,
    ) -> Result<(), TransformFault> {
        let mut counts = [0u64; MAX_CHANGES];
        let mut run = Run::default();
        for &pick in picks {
            let mark = self.marks.get(pick as usize).copied().flatten();
            let count = mark.and_then(|mark| counts.get_mut(usize::from(mark)));
            if let (Some(count), Some(range)) = (count, self.table.range(pick)) {
                *count = count.saturating_add(1);
                run.add(range, &self.table, out);
            } else {
                run.end(&self.table, out);
                buffers.translate_row(transform, source.row(pick), Subjects::Players, out)?;
            }
        }
        run.end(&self.table, out);
        for (change, count) in self.changes.iter().zip(counts) {
            if count > 0 {
                transform.add_tally(&change.times(count));
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Run(Range<usize>);

impl Run {
    #[inline]
    fn add(&mut self, row: Range<usize>, table: &RowTable, out: &mut BytesMut) {
        if row.start == self.0.end {
            self.0.end = row.end;
        } else {
            self.end(table, out);
            self.0 = row;
        }
    }

    fn end(&mut self, table: &RowTable, out: &mut BytesMut) {
        let bytes = table.records().get(self.0.clone()).unwrap_or_default();
        out.extend_from_slice(bytes);
        self.0 = 0..0;
    }
}

pub(crate) fn write_picks(
    source: &RowTable,
    picks: &[u32],
    made: Option<&MadeRows>,
    transform: &mut Transform,
    buffers: &mut ConnectionBuffers,
    out: &mut BytesMut,
) -> Result<(), TransformFault> {
    if let Some(made) = made {
        return made.write_picks(source, picks, transform, buffers, out);
    }
    if matches!(transform, Transform::Native) {
        let mut run = Run::default();
        for range in picks.iter().filter_map(|&pick| source.range(pick)) {
            run.add(range, source, out);
        }
        run.end(source, out);
        return Ok(());
    }
    for &pick in picks {
        buffers.translate_row(transform, source.row(pick), Subjects::Players, out)?;
    }
    Ok(())
}
