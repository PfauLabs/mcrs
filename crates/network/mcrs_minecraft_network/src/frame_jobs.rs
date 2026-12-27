use std::{mem, vec};

use bytes::{BufMut, Bytes, BytesMut};
use mcrs_minecraft_protocol::frame::{Budget, FrameTransform, Subjects, Translated};
use mcrs_minecraft_protocol::{Encode, PacketEncoder, PacketUnpacker, VarInt, write_raw_record};

use crate::Instant;
use crate::frame_output::{FrameIds, POOLED_SOURCE_BYTES, packet_id};
use crate::outbound::{FrameBuffers, only_packet};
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
        let (translated, output) = buffers
            .translate_packet(transform, unpacked, Subjects::Any)
            .map_err(|fault| match shape {
                SharedShape::Packed { .. } => NoFrame::Failed(EndReason::Transform(fault)),
                _ => NoFrame::Refused,
            })?;
        let packet = only_packet(translated, output).ok_or(NoFrame::Refused)?;
        if translated == Translated::Written {
            return Ok(Bytes::copy_from_slice(output));
        }
        let mut record = BytesMut::new();
        write_raw_record(&mut record, packet).map_err(|_| NoFrame::Refused)?;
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

struct FrameMaker<T: FrameTransform> {
    buffers: FrameBuffers<T>,
    encoder: PacketEncoder,
}

impl<T: FrameTransform> Default for FrameMaker<T> {
    fn default() -> Self {
        Self {
            buffers: FrameBuffers::default(),
            encoder: PacketEncoder::default(),
        }
    }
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
                let mut transform = transform.clone();
                transform.set_tally(&T::Tally::default());
                lent.push(LentTransform {
                    form: form.clone(),
                    transform,
                });
            }
        }
    }
}

pub struct PlannedForms<T: FrameTransform>(Vec<PlannedForm<T::SharedForm>>);

struct PlannedForm<Form> {
    key: PacketKey,
    target: FrameTarget<Form>,
}

impl<T: FrameTransform> Default for PlannedForms<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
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
    forms: PlannedForms<T>,
    jobs: Vec<FrameJob<T>>,
    lent: Vec<LentTransform<T>>,
    ends: Vec<FormEnd<T::Tally>>,
    planned: Instant,
}

impl<T: FrameTransform> FrameTask<T> {
    fn new() -> Self {
        Self {
            forms: PlannedForms::default(),
            jobs: Vec::new(),
            lent: Vec::new(),
            ends: Vec::new(),
            planned: Instant::now(),
        }
    }

    fn add(&mut self, job: FrameJob<T>) {
        self.forms.0.push(PlannedForm {
            key: job.key(),
            target: job.wanted.target.clone(),
        });
        self.jobs.push(job);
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
    pub fn take_forms(&mut self) -> PlannedForms<T> {
        mem::take(&mut self.forms)
    }

    #[must_use]
    pub fn run(mut self) -> MadeFrames<T> {
        let work = PoolWork::measure(PoolWorkKind::Frames, self.planned, || {
            self.make();
            self.ends.len()
        });
        MadeFrames {
            ends: self.ends,
            work,
        }
    }

    fn make(&mut self) {
        let mut unpacker = PacketUnpacker::default();
        let FrameMaker {
            mut buffers,
            mut encoder,
        } = FrameMaker::<T>::default();
        for jobs in self.jobs.chunk_by_mut(FrameJob::has_source_of) {
            let Some(WantedFrame { source, shape, .. }) = jobs.first().map(|job| &job.wanted)
            else {
                continue;
            };
            let source = source.clone();
            let unpacked = match *shape {
                SharedShape::Packed { packed_at } => unpacker.unpack(&source, packed_at),
                SharedShape::Packet | SharedShape::Run(_) | SharedShape::Body => Ok(&source[..]),
            };
            for job in jobs {
                let unpacked = match unpacked {
                    Ok(unpacked) => unpacked,
                    Err(error) => {
                        self.ends
                            .push(Err(NoFrame::Failed(EndReason::Frame(error))));
                        continue;
                    }
                };
                let form = &job.wanted.target.form;
                let lent = self.lent.iter_mut().find(|lent| lent.form == *form);
                if let Some(lent) = lent.filter(|_| job.is_untranslated()) {
                    job.translate(unpacked, &mut lent.transform, &mut buffers);
                }
                self.ends.push(job.frame(unpacked, &mut encoder));
            }
        }
    }
}

pub struct MadeFrames<T: FrameTransform> {
    ends: Vec<FormEnd<T::Tally>>,
    pub work: PoolWork,
}

pub struct FrameJobs<T: FrameTransform> {
    at_once: Vec<FrameJob<T>>,
    pooled: Vec<FrameJob<T>>,
    tasks: Vec<FrameTask<T>>,
    maker: FrameMaker<T>,
}

impl<T: FrameTransform> Default for FrameJobs<T> {
    fn default() -> Self {
        Self {
            at_once: Vec::new(),
            pooled: Vec::new(),
            tasks: Vec::new(),
            maker: FrameMaker::default(),
        }
    }
}

impl<T: FrameTransform> FrameJobs<T> {
    pub fn start(
        &mut self,
        frames: &mut SharedFrames<T>,
        threads: usize,
        mut lend: impl FnMut(u64, TransformRequest<'_, T>),
    ) -> vec::Drain<'_, FrameTask<T>> {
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
        for task in &mut self.tasks {
            for form in &task.forms.0 {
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
        let FrameMaker { buffers, encoder } = &mut self.maker;
        for mut job in self.at_once.drain(..) {
            if job.is_untranslated() {
                let lender = job.wanted.lender;
                lend(
                    lender,
                    TransformRequest(Request::Translate(&mut job, buffers)),
                );
            }
            if job.fits_tick() {
                let end = job.frame(&job.wanted.source, encoder);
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
                .and_then(|task| task.jobs.last())
                .is_some_and(|last| last.has_source_of(&job));
            match last {
                Some(task) if is_same => task.add(job),
                Some(task) if has_room(taken, bytes) => {
                    taken = taken.saturating_add(1);
                    bytes = bytes.saturating_add(source_bytes);
                    task.add(job);
                }
                _ => {
                    taken = 1;
                    bytes = source_bytes;
                    let mut task = FrameTask::new();
                    task.add(job);
                    self.tasks.push(task);
                }
            }
        }
    }
}
