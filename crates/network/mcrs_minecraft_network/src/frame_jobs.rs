use std::time::Duration;

use bytes::{BufMut, Bytes, BytesMut};
use mcrs_minecraft_protocol::frame::{Budget, FrameTransform, Subjects};
use mcrs_minecraft_protocol::{Encode, PacketEncoder, PacketUnpacker, VarInt};
use mcrs_minecraft_protocol::{record_packets, write_raw_record};

use crate::Instant;
use crate::frame_output::{FrameIds, packet_id};
use crate::outbound::{FrameBuffers, only_packet};
use crate::session_end::EndReason;
use crate::shared_frames::{
    FormState, FoundFrame, FrameTarget, MadeForm, PacketKey, Packets, SharedFrames, SharedShape,
    WantedFrame, common_id,
};

enum Unmade {
    Compresses,
    Refused,
    Failed(EndReason),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Tick,
    Pool,
}

type Made<T> = Result<MadeForm<<T as FrameTransform>::Tally>, Unmade>;

pub struct FrameJob<T: FrameTransform> {
    source: Bytes,
    target: FrameTarget<T::SharedForm>,
    shape: SharedShape,
    lender: u64,
    state: Option<FormState<T::Tally>>,
}

impl<T: FrameTransform> FrameJob<T> {
    fn of(wanted: &WantedFrame<'_, T::SharedForm>) -> Self {
        Self {
            source: wanted.source.clone(),
            target: wanted.target.clone(),
            shape: wanted.shape,
            lender: wanted.lender,
            state: None,
        }
    }

    #[must_use]
    pub fn lender(&self) -> u64 {
        self.lender
    }

    fn has_source_of(&self, other: &Self) -> bool {
        PacketKey::of(&self.source) == PacketKey::of(&other.source)
    }

    fn translates(&self) -> bool {
        T::translates(&self.target.form)
    }

    pub(crate) fn make_at_once(&mut self, transform: &mut T, maker: &mut FrameMaker<T>) {
        let made = self.make(Place::Tick, &self.source, Some(transform), maker);
        self.set_made(made);
    }

    fn set_made(&mut self, made: Made<T>) {
        self.state = match made {
            Ok(made) => Some(FormState::Ready(made)),
            Err(Unmade::Failed(reason)) => Some(FormState::Failed(reason)),
            Err(Unmade::Refused) => Some(FormState::Refused),
            Err(Unmade::Compresses) => None,
        };
    }

    fn make(
        &self,
        place: Place,
        unpacked: &[u8],
        transform: Option<&mut T>,
        maker: &mut FrameMaker<T>,
    ) -> Made<T> {
        let FrameMaker { buffers, encoder } = maker;
        if self.translates() {
            let transform = transform.ok_or(Unmade::Refused)?;
            let before = transform.tally();
            let made = self.translate(place, unpacked, transform, &before, buffers, encoder);
            transform.set_tally(&before);
            return made;
        }
        let packets = match self.shape {
            SharedShape::Packet | SharedShape::Packed { .. } => Packets::One(unpacked),
            SharedShape::Run(_) => Packets::Records(unpacked),
            SharedShape::Body => {
                let body = encoder.deflate_body(unpacked).map(MadeForm::Body);
                return body
                    .map_err(|error| Unmade::Failed(EndReason::Budget(Budget::Output(error))));
            }
        };
        self.frame(place, encoder, packets, T::Tally::default())
    }

    fn settle(&self, state: FormState<T::Tally>, frames: &mut SharedFrames<T>) -> u64 {
        let packets = match (&state, self.shape) {
            (FormState::Ready(_), SharedShape::Run(_)) => {
                record_packets(&self.source).count() as u64
            }
            (FormState::Ready(_), _) => 1,
            _ => 0,
        };
        let is_shared = frames.settle(&self.source, &self.target, state);
        if is_shared { packets } else { 0 }
    }

    fn translate(
        &self,
        place: Place,
        unpacked: &[u8],
        transform: &mut T,
        before: &T::Tally,
        buffers: &mut FrameBuffers<T>,
        encoder: &mut PacketEncoder,
    ) -> Made<T> {
        let records;
        let packets = match self.shape {
            SharedShape::Packet | SharedShape::Packed { .. } => {
                let (translated, output) = buffers
                    .translate_packet(transform, unpacked, Subjects::Any)
                    .map_err(|fault| match self.shape {
                        SharedShape::Packed { .. } => Unmade::Failed(EndReason::Transform(fault)),
                        _ => Unmade::Refused,
                    })?;
                Packets::One(only_packet(translated, output).ok_or(Unmade::Refused)?)
            }
            SharedShape::Run(subjects) => {
                if subjects == Subjects::Any {
                    common_id(Packets::Records(&self.source).iter()).ok_or(Unmade::Refused)?;
                }
                records = buffers
                    .translate_records(transform, self.source.clone(), subjects)
                    .map_err(|_| Unmade::Refused)?;
                Packets::Records(&records)
            }
            SharedShape::Body => return Err(Unmade::Refused),
        };
        self.frame(place, encoder, packets, transform.tally_since(before))
    }

    fn frame(
        &self,
        place: Place,
        encoder: &mut PacketEncoder,
        packets: Packets<'_>,
        change: T::Tally,
    ) -> Made<T> {
        if place == Place::Tick && packets.compress(self.target.compression) {
            return Err(Unmade::Compresses);
        }
        let ids = match self.shape {
            SharedShape::Run(Subjects::Introduced) => ids_of_each(packets),
            _ => common_id(packets.iter()).map(FrameIds::Same),
        };
        let ids = ids.ok_or(Unmade::Refused)?;
        let is_fact = |packet: &&[u8]| packet_id(packet).is_some_and(|id| id < 0);
        let mut facts = BytesMut::new();
        for fact in packets.iter().filter(is_fact) {
            write_raw_record(&mut facts, fact).map_err(|_| Unmade::Refused)?;
        }
        let mut count = 0u32;
        let mut wire = packets.iter().filter(|packet| !is_fact(packet));
        let encoded = wire.try_for_each(|packet| {
            count = count.saturating_add(1);
            encoder.append_encoded(packet, self.target.compression)
        });
        let frames = Bytes::copy_from_slice(encoder.framed());
        encoder.clear();
        encoded.map_err(|error| Unmade::Failed(EndReason::Budget(Budget::Output(error))))?;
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

pub struct FrameMaker<T: FrameTransform> {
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

struct LentTransform<T: FrameTransform> {
    form: T::SharedForm,
    lender: u64,
    transform: Option<T>,
}

pub struct PlannedFrames<T: FrameTransform> {
    pub sources: Vec<PacketKey>,
    pub task: FrameTask<T>,
}

impl<T: FrameTransform> PlannedFrames<T> {
    fn new() -> Self {
        Self {
            sources: Vec::new(),
            task: FrameTask::new(),
        }
    }

    fn has_room_for(&self, source: PacketKey, sources: usize) -> bool {
        self.sources.len() < sources || self.sources.last() == Some(&source)
    }

    fn add(&mut self, source: PacketKey, job: FrameJob<T>) {
        if self.sources.last() != Some(&source) {
            self.sources.push(source);
        }
        self.task.add(job);
    }
}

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

    fn add(&mut self, job: FrameJob<T>) {
        let form = &job.target.form;
        if job.translates() && self.lent.iter().all(|lent| lent.form != *form) {
            self.lent.push(LentTransform {
                form: form.clone(),
                lender: job.lender,
                transform: None,
            });
        }
        self.jobs.push(job);
    }

    pub fn transforms(&mut self) -> impl Iterator<Item = (u64, &mut Option<T>)> {
        let lent = self.lent.iter_mut();
        lent.map(|lent| (lent.lender, &mut lent.transform))
    }

    #[must_use]
    pub fn run(mut self) -> MadeFrames<T> {
        let started = Instant::now();
        self.make();
        MadeFrames {
            run: started.elapsed(),
            wait: started.saturating_duration_since(self.planned),
            jobs: self.jobs,
        }
    }

    fn make(&mut self) {
        let mut unpacker = PacketUnpacker::default();
        let mut maker = FrameMaker::default();
        for jobs in self.jobs.chunk_by_mut(FrameJob::has_source_of) {
            let Some(first) = jobs.first() else {
                continue;
            };
            let source = first.source.clone();
            let unpacked = match first.shape {
                SharedShape::Packed { packed_at } => unpacker.unpack(&source, packed_at),
                SharedShape::Packet | SharedShape::Run(_) | SharedShape::Body => Ok(&source[..]),
            };
            for job in jobs {
                let mut lent = self.lent.iter_mut();
                let lent = lent.find(|lent| lent.form == job.target.form);
                let transform = lent.and_then(|lent| lent.transform.as_mut());
                let made = unpacked
                    .map_err(|error| Unmade::Failed(EndReason::Frame(error)))
                    .and_then(|unpacked| job.make(Place::Pool, unpacked, transform, &mut maker));
                job.set_made(made);
            }
        }
    }
}

pub struct MadeFrames<T: FrameTransform> {
    jobs: Vec<FrameJob<T>>,
    pub run: Duration,
    pub wait: Duration,
}

impl<T: FrameTransform> MadeFrames<T> {
    #[must_use]
    pub fn count(&self) -> usize {
        self.jobs.len()
    }

    pub fn settle(self, frames: &mut SharedFrames<T>) -> u64 {
        let packets = self.jobs.into_iter().filter_map(|mut job| {
            let state = job.state.take()?;
            Some(job.settle(state, frames))
        });
        packets.fold(0, u64::saturating_add)
    }
}

pub struct FrameJobs<T: FrameTransform> {
    at_once: Vec<FrameJob<T>>,
    pooled: Vec<FrameJob<T>>,
    tasks: Vec<PlannedFrames<T>>,
}

impl<T: FrameTransform> Default for FrameJobs<T> {
    fn default() -> Self {
        Self {
            at_once: Vec::new(),
            pooled: Vec::new(),
            tasks: Vec::new(),
        }
    }
}

impl<T: FrameTransform> FrameJobs<T> {
    pub fn plan(&mut self, frames: &mut SharedFrames<T>) {
        for wanted in frames.wanted() {
            let jobs = if wanted.is_large() {
                &mut self.pooled
            } else {
                &mut self.at_once
            };
            jobs.push(FrameJob::of(&wanted));
        }
    }

    pub fn at_once(&mut self) -> impl Iterator<Item = &mut FrameJob<T>> {
        self.at_once.iter_mut()
    }

    pub fn settle(&mut self, frames: &mut SharedFrames<T>) -> u64 {
        let mut packets = 0u64;
        for mut job in self.at_once.drain(..) {
            match job.state.take() {
                Some(state) => packets = packets.saturating_add(job.settle(state, frames)),
                None => self.pooled.push(job),
            }
        }
        for job in &self.pooled {
            frames.settle(&job.source, &job.target, FormState::Making);
        }
        packets
    }

    pub fn tasks(&mut self, threads: usize) -> impl Iterator<Item = PlannedFrames<T>> {
        let sources = self.pooled.chunk_by(FrameJob::has_source_of).count();
        let full = sources.saturating_sub(1).checked_div(threads);
        let sources = full.map_or(sources, |full| full.saturating_add(1));
        for job in self.pooled.drain(..) {
            let source = PacketKey::of(&job.source);
            let last = self.tasks.last();
            if last.is_none_or(|last| !last.has_room_for(source, sources)) {
                self.tasks.push(PlannedFrames::new());
            }
            if let Some(last) = self.tasks.last_mut() {
                last.add(source, job);
            }
        }
        self.tasks.drain(..)
    }
}
