use std::vec;

use bytes::{BufMut, Bytes, BytesMut};
use mcrs_minecraft_protocol::frame::{Budget, FrameTransform, Subjects};
use mcrs_minecraft_protocol::{
    Encode, PacketEncoder, PacketUnpacker, RECORD_LENGTH_BYTES, VarInt, write_raw_record,
};

use crate::Instant;
use crate::frame_output::{FrameIds, POOLED_SOURCE_BYTES, packet_id};
use crate::outbound::{AppendError, FrameBuffers, only_record};
use crate::session_end::EndReason;
use crate::shared_frames::{
    FormEnd, FoundFrame, FrameTarget, MadeForm, NoFrame, PacketKey, Packets, SharedFrames,
    SharedRecords, SharedShape, WantedFrame, common_id,
};
use crate::traffic::{PoolWork, PoolWorkKind};

struct FrameJob<T: FrameTransform> {
    wanted: WantedFrame<T::SharedForm>,
    content: Content<T::Tally>,
}

enum Content<Tally> {
    Source,
    Untranslated,
    Translated(SharedRecords<Tally>),
    Unusable(NoFrame),
}

impl<T: FrameTransform> FrameJob<T> {
    fn new(wanted: WantedFrame<T::SharedForm>) -> Self {
        let content = if T::translates(&wanted.target.form) {
            Content::Untranslated
        } else {
            Content::Source
        };
        Self { wanted, content }
    }

    fn key(&self) -> PacketKey {
        PacketKey::of(&self.wanted.source)
    }

    fn has_source_of(&self, other: &Self) -> bool {
        self.key() == other.key()
    }

    fn is_untranslated(&self) -> bool {
        matches!(self.content, Content::Untranslated)
    }

    fn fits_tick(&self) -> bool {
        match &self.content {
            Content::Source | Content::Unusable(_) => true,
            Content::Untranslated => false,
            Content::Translated(SharedRecords { records, .. }) => {
                !Packets::Records(records).compress(self.wanted.target.compression)
            }
        }
    }

    fn translate(&mut self, unpacked: &[u8], transform: &mut T, buffers: &mut FrameBuffers<T>) {
        let before = transform.tally();
        let records = self.translated_records(unpacked, transform, buffers);
        let change = transform.tally_since(&before);
        transform.set_tally(&before);
        self.content = match records {
            Ok(records) => Content::Translated(SharedRecords { records, change }),
            Err(unusable) => Content::Unusable(unusable),
        };
    }

    fn translated_records(
        &self,
        unpacked: &[u8],
        transform: &mut T,
        buffers: &mut FrameBuffers<T>,
    ) -> Result<Bytes, NoFrame> {
        let WantedFrame { source, shape, .. } = &self.wanted;
        match *shape {
            SharedShape::Run(subjects) => {
                if subjects == Subjects::Any {
                    common_id(Packets::Records(source).iter()).ok_or(NoFrame::Refused)?;
                }
                let records = buffers.translate_records(transform, source.clone(), subjects);
                return records.map_err(|_| NoFrame::Refused);
            }
            SharedShape::Body => return Err(NoFrame::Refused),
            SharedShape::Packet | SharedShape::Packed { .. } => {}
        }
        let is_packed = matches!(shape, SharedShape::Packed { .. });
        let mut record =
            BytesMut::with_capacity(RECORD_LENGTH_BYTES.saturating_add(unpacked.len()));
        buffers
            .translate_onto(transform, unpacked, Subjects::Any, &mut record)
            .map_err(|error| match error {
                AppendError::Transform(fault) if is_packed => {
                    NoFrame::Failed(EndReason::Transform(fault))
                }
                AppendError::Transform(_) | AppendError::Encode(_) => NoFrame::Refused,
            })?;
        only_record(&record).ok_or(NoFrame::Refused)?;
        Ok(record.freeze())
    }

    fn frame(&self, unpacked: &[u8], encoder: &mut PacketEncoder) -> FormEnd<T::Tally> {
        let WantedFrame { shape, target, .. } = &self.wanted;
        let budget = |error| NoFrame::Failed(EndReason::Budget(Budget::Output(error)));
        let (packets, change) = match &self.content {
            Content::Translated(SharedRecords { records, change }) => {
                (Packets::Records(records), *change)
            }
            Content::Untranslated => return Err(NoFrame::Refused),
            &Content::Unusable(unusable) => return Err(unusable),
            Content::Source => {
                let packets = match shape {
                    SharedShape::Packet | SharedShape::Packed { .. } => Packets::One(unpacked),
                    SharedShape::Run(_) => Packets::Records(unpacked),
                    SharedShape::Body => {
                        let body = encoder.deflate_body(unpacked).map(MadeForm::Body);
                        return body.map_err(budget);
                    }
                };
                (packets, T::Tally::default())
            }
        };
        let ids = match shape {
            SharedShape::Run(Subjects::Introduced) => ids_of_each(packets),
            _ => common_id(packets.iter()).map(FrameIds::Same),
        };
        let ids = ids.ok_or(NoFrame::Refused)?;
        let is_fact = |packet: &&[u8]| packet_id(packet).is_some_and(|id| id < 0);
        let mut facts = BytesMut::new();
        for fact in packets.iter().filter(is_fact) {
            write_raw_record(&mut facts, fact).map_err(|_| NoFrame::Refused)?;
        }
        let mut count = 0u32;
        let mut wire = packets.iter().filter(|packet| !is_fact(packet));
        let encoded = wire.try_for_each(|packet| {
            count = count.saturating_add(1);
            encoder.append_encoded(packet, target.compression)
        });
        let frames = Bytes::copy_from_slice(encoder.framed());
        encoder.clear();
        encoded.map_err(budget)?;
        Ok(MadeForm::Frames(FoundFrame {
            facts: facts.freeze(),
            frames,
            ids,
            count,
            change,
        }))
    }
}

fn ids_of_each(packets: Packets<'_>) -> Option<FrameIds> {
    let mut ids = BytesMut::new();
    for id in packets.iter().filter_map(packet_id).filter(|id| *id >= 0) {
        VarInt(id).encode((&mut ids).writer()).ok()?;
    }
    Some(FrameIds::Each(ids.freeze()))
}

pub struct TransformRequest<'a, T: FrameTransform>(Request<'a, T>);

enum Request<'a, T: FrameTransform> {
    Translate(&'a mut FrameJob<T>, &'a mut FrameBuffers<T>),
    Clone(&'a mut Vec<LentTransform<T>>, &'a T::SharedForm),
}

struct LentTransform<T: FrameTransform> {
    form: T::SharedForm,
    transform: T,
}

impl<T: FrameTransform> TransformRequest<'_, T> {
    pub(crate) fn serve(self, transform: &mut T) {
        match self.0 {
            Request::Translate(job, buffers) => {
                let source = job.wanted.source.clone();
                job.translate(&source, transform, buffers);
            }
            Request::Clone(lent, form) => {
                let mut transform = transform.clone_for_frames();
                transform.set_tally(&T::Tally::default());
                lent.push(LentTransform {
                    form: form.clone(),
                    transform,
                });
            }
        }
    }
}

#[must_use = "the forms of a task wait until they end"]
pub struct PlannedForms<T: FrameTransform>(Vec<PlannedForm<T::SharedForm>>);

struct PlannedForm<Form> {
    key: PacketKey,
    target: FrameTarget<Form>,
}

impl<T: FrameTransform> PlannedForms<T> {
    pub fn sources(&self) -> impl Iterator<Item = PacketKey> {
        self.0.iter().map(|form| form.key)
    }

    pub fn end(&self, made: Option<MadeFrames<T>>, frames: &mut SharedFrames<T>) {
        let mut ends = made.into_iter().flat_map(|made| made.ends);
        for PlannedForm { key, target } in &self.0 {
            let failed = Err(NoFrame::Failed(EndReason::Internal));
            frames.end(*key, target, ends.next().unwrap_or(failed));
        }
    }
}

#[must_use = "the forms of a task wait until the task ends"]
pub struct FrameTask<T: FrameTransform> {
    jobs: Vec<FrameJob<T>>,
    lent: Vec<LentTransform<T>>,
    planned: Instant,
}

impl<T: FrameTransform> FrameTask<T> {
    fn new() -> Self {
        Self {
            jobs: Vec::new(),
            lent: Vec::new(),
            planned: Instant::now(),
        }
    }

    fn borrow_transforms(&mut self, lend: &mut impl FnMut(u64, TransformRequest<'_, T>)) {
        for job in self.jobs.iter().filter(|job| job.is_untranslated()) {
            let form = &job.wanted.target.form;
            if self.lent.iter().all(|lent| lent.form != *form) {
                let request = Request::Clone(&mut self.lent, form);
                lend(job.wanted.lender, TransformRequest(request));
            }
        }
    }

    #[must_use]
    pub fn run(self) -> MadeFrames<T> {
        let Self {
            jobs,
            lent,
            planned,
        } = self;
        let mut run = TaskRun {
            lent,
            buffers: FrameBuffers::default(),
            encoder: PacketEncoder::default(),
            ends: Vec::new(),
        };
        let work = PoolWork::measure(PoolWorkKind::Frames, planned, || {
            run.make(jobs);
            run.ends.len()
        });
        MadeFrames {
            ends: run.ends,
            work,
        }
    }
}

struct TaskRun<T: FrameTransform> {
    lent: Vec<LentTransform<T>>,
    buffers: FrameBuffers<T>,
    encoder: PacketEncoder,
    ends: Vec<FormEnd<T::Tally>>,
}

impl<T: FrameTransform> TaskRun<T> {
    fn make(&mut self, jobs: Vec<FrameJob<T>>) {
        let mut unpacker = PacketUnpacker::default();
        let mut jobs = jobs.into_iter().peekable();
        while let Some(first) = jobs.next() {
            let WantedFrame { source, shape, .. } = &first.wanted;
            let source = source.clone();
            let unpacked = match *shape {
                SharedShape::Packed { packed_at } => unpacker.unpack(&source, packed_at),
                SharedShape::Packet | SharedShape::Run(_) | SharedShape::Body => Ok(&source[..]),
            };
            let mut next = Some(first);
            while let Some(job) = next {
                let end = match unpacked {
                    Ok(unpacked) => self.end_of(job, unpacked),
                    Err(error) => Err(NoFrame::Failed(EndReason::Frame(error))),
                };
                self.ends.push(end);
                next = jobs.next_if(|next| next.key() == PacketKey::of(&source));
            }
        }
    }

    fn end_of(&mut self, mut job: FrameJob<T>, unpacked: &[u8]) -> FormEnd<T::Tally> {
        let form = &job.wanted.target.form;
        let lent = self.lent.iter_mut().find(|lent| lent.form == *form);
        if let Some(lent) = lent.filter(|_| job.is_untranslated()) {
            job.translate(unpacked, &mut lent.transform, &mut self.buffers);
        }
        job.frame(unpacked, &mut self.encoder)
    }
}

pub struct MadeFrames<T: FrameTransform> {
    ends: Vec<FormEnd<T::Tally>>,
    pub work: PoolWork,
}

type PlannedTask<T> = (PlannedForms<T>, FrameTask<T>);

pub struct FrameJobs<T: FrameTransform> {
    at_once: Vec<FrameJob<T>>,
    pooled: Vec<FrameJob<T>>,
    tasks: Vec<PlannedTask<T>>,
    buffers: FrameBuffers<T>,
    encoder: PacketEncoder,
}

impl<T: FrameTransform> Default for FrameJobs<T> {
    fn default() -> Self {
        Self {
            at_once: Vec::new(),
            pooled: Vec::new(),
            tasks: Vec::new(),
            buffers: FrameBuffers::default(),
            encoder: PacketEncoder::default(),
        }
    }
}

impl<T: FrameTransform> FrameJobs<T> {
    pub fn start(
        &mut self,
        frames: &mut SharedFrames<T>,
        threads: usize,
        mut lend: impl FnMut(u64, TransformRequest<'_, T>),
    ) -> vec::Drain<'_, (PlannedForms<T>, FrameTask<T>)> {
        for wanted in frames.wanted() {
            let jobs = if wanted.is_large() {
                &mut self.pooled
            } else {
                &mut self.at_once
            };
            jobs.push(FrameJob::new(wanted));
        }
        self.make_at_once(frames, &mut lend);
        self.group(threads);
        for (forms, task) in &mut self.tasks {
            for form in &forms.0 {
                frames.begin(form.key, &form.target);
            }
            task.borrow_transforms(&mut lend);
        }
        self.tasks.drain(..)
    }

    fn make_at_once(
        &mut self,
        frames: &mut SharedFrames<T>,
        lend: &mut impl FnMut(u64, TransformRequest<'_, T>),
    ) {
        for mut job in self.at_once.drain(..) {
            if job.is_untranslated() {
                let lender = job.wanted.lender;
                lend(
                    lender,
                    TransformRequest(Request::Translate(&mut job, &mut self.buffers)),
                );
            }
            if job.fits_tick() {
                let end = job.frame(&job.wanted.source, &mut self.encoder);
                frames.end(job.key(), &job.wanted.target, end);
            } else {
                self.pooled.push(job);
            }
        }
    }

    fn group(&mut self, threads: usize) {
        let sources = self.pooled.chunk_by(FrameJob::has_source_of).count();
        let mut taken = 0usize;
        let mut bytes = 0usize;
        let has_room = |taken: usize, bytes: usize| {
            taken.saturating_mul(threads) < sources || bytes < POOLED_SOURCE_BYTES
        };
        for job in self.pooled.drain(..) {
            let source_bytes = job.wanted.source.len();
            let last = self.tasks.last_mut();
            let is_same = last
                .as_ref()
                .and_then(|(_, task)| task.jobs.last())
                .is_some_and(|last| last.has_source_of(&job));
            match last {
                Some(task) if is_same => add_job(task, job),
                Some(task) if has_room(taken, bytes) => {
                    taken = taken.saturating_add(1);
                    bytes = bytes.saturating_add(source_bytes);
                    add_job(task, job);
                }
                _ => {
                    taken = 1;
                    bytes = source_bytes;
                    let mut task = (PlannedForms(Vec::new()), FrameTask::new());
                    add_job(&mut task, job);
                    self.tasks.push(task);
                }
            }
        }
    }
}

fn add_job<T: FrameTransform>((forms, task): &mut PlannedTask<T>, job: FrameJob<T>) {
    forms.0.push(PlannedForm {
        key: job.key(),
        target: job.wanted.target.clone(),
    });
    task.jobs.push(job);
}
