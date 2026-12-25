use std::ops::Range;

use bytes::BytesMut;
use mcrs_engine_tile_delta::{RowBatch, RowTable};
use mcrs_minecraft_engine_bus::BatchNumber;
use mcrs_minecraft_engine_connection::ConnectionBuffers;
use mcrs_minecraft_network::TransformLoan;
use mcrs_minecraft_protocol::frame::{FrameTransform, Subjects, TransformFault};
use mcrs_minecraft_protocol_translation::{SharedForm, Transform};

type Tally = <Transform as FrameTransform>::Tally;

const MAX_CHANGES: usize = 64;

#[derive(Debug, Default)]
pub struct CrowdBatches {
    next: u64,
    held: Vec<(BatchNumber, RowBatch)>,
}

impl CrowdBatches {
    pub fn hold(&mut self, batch: RowBatch) -> BatchNumber {
        let number = BatchNumber(self.next);
        self.next = self.next.wrapping_add(1);
        self.held.push((number, batch));
        number
    }

    #[must_use]
    pub fn get(&self, number: BatchNumber) -> Option<&RowBatch> {
        let mut held = self.held.iter();
        held.find(|(held, _)| *held == number)
            .map(|(_, batch)| batch)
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
    pub(crate) lender: u64,
}

impl RowDemands {
    pub(crate) fn add(&mut self, new: RowDemand) {
        let is_same = |known: &&mut RowDemand| known.batch == new.batch && known.form == new.form;
        match self.0.iter_mut().find(is_same) {
            Some(known) => known.picks = known.picks.saturating_add(new.picks),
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

    pub(crate) fn plan(&mut self, batches: &CrowdBatches) {
        for form in &mut self.forms {
            form.loan = None;
            form.made.iter_mut().for_each(MadeRows::clear);
        }
        for demand in self.demands.0.drain(..) {
            let rows = batches
                .get(demand.batch)
                .map(|batch| batch.table.rows().len());
            if rows.is_none_or(|rows| demand.picks < rows) {
                continue;
            }
            let known = self.forms.iter().position(|form| form.form == demand.form);
            let index = known.unwrap_or(self.forms.len());
            if known.is_none() {
                self.forms.push(RowForm::new(demand.form));
            }
            if let Some(form) = self.forms.get_mut(index) {
                form.want(demand.batch, demand.lender);
            }
        }
    }

    pub(crate) fn loans(&mut self) -> impl Iterator<Item = &mut TransformLoan<Transform>> {
        self.forms.iter_mut().filter_map(|form| form.loan.as_mut())
    }

    pub(crate) fn wanted(&mut self) -> impl Iterator<Item = &mut RowForm> {
        self.forms.iter_mut().filter(|form| form.loan.is_some())
    }

    pub(crate) fn find(&self, form: &SharedForm, batch: BatchNumber) -> Option<&MadeRows> {
        let form = self.forms.iter().find(|made| made.form == *form)?;
        form.made.iter().find(|made| made.batch == Some(batch))
    }
}

pub(crate) struct RowForm {
    form: SharedForm,
    loan: Option<TransformLoan<Transform>>,
    buffers: ConnectionBuffers,
    made: Vec<MadeRows>,
}

impl RowForm {
    fn new(form: SharedForm) -> Self {
        Self {
            form,
            loan: None,
            buffers: ConnectionBuffers::default(),
            made: Vec::new(),
        }
    }

    fn want(&mut self, batch: BatchNumber, lender: u64) {
        self.loan.get_or_insert_with(|| TransformLoan::of(lender));
        match self.made.iter_mut().find(|made| made.batch.is_none()) {
            Some(spare) => spare.batch = Some(batch),
            None => self.made.push(MadeRows {
                batch: Some(batch),
                ..MadeRows::default()
            }),
        }
    }

    pub(crate) fn run(&mut self, batches: &CrowdBatches) {
        let Some(loan) = &mut self.loan else {
            return;
        };
        let transform = loan.transform();
        let is_shared = transform.records_form().as_ref() == Some(&self.form);
        for made in &mut self.made {
            let source = made.batch.and_then(|batch| batches.get(batch));
            let is_made = source.is_some_and(|source| {
                is_shared && made.translate(&source.table, transform, &mut self.buffers)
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
        transform: &mut Transform,
        buffers: &mut ConnectionBuffers,
    ) -> bool {
        let before = transform.tally();
        for row in source.rows() {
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
            match (count, self.table.range(pick)) {
                (Some(count), Some(range)) => {
                    *count = count.saturating_add(1);
                    run.add(range, &self.table, out);
                }
                _ => {
                    run.end(&self.table, out);
                    buffers.translate_row(transform, source.row(pick), Subjects::Players, out)?;
                }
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
