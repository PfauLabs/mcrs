use std::iter;
use std::time::Duration;

use bytes::{BufMut, Bytes, BytesMut};
use mcrs_minecraft_protocol::frame::{FrameError, FrameTransform, Subjects};
use mcrs_minecraft_protocol::{Encode, PacketEncoder, PacketUnpacker, VarInt};
use mcrs_minecraft_protocol::{record_packets, write_raw_record};

use crate::Instant;
use crate::frame_output::{FrameIds, packet_id};
use crate::outbound::{FrameBuffers, only_packet};
use crate::shared_frames::{
    FormState, FoundFrame, FrameTarget, MadeForm, PacketKey, Packets, SharedFrames, SharedShape,
    WantedFrame, common_id,
};

pub struct FrameJob<T: FrameTransform> {
    source: Bytes,
    target: FrameTarget<T::SharedForm>,
    shape: SharedShape,
    lender: u64,
    transform: Option<T>,
    made: Option<Result<MadeForm<T::Tally>, FrameError>>,
}

impl<T: FrameTransform> FrameJob<T> {
    fn of(wanted: &WantedFrame<'_, T::SharedForm>) -> Self {
        Self {
            source: wanted.source.clone(),
            target: wanted.target.clone(),
            shape: wanted.shape,
            lender: wanted.lender,
            transform: None,
            made: None,
        }
    }

    #[must_use]
    pub fn lender(&self) -> u64 {
        self.lender
    }

    fn translates(&self) -> bool {
        T::translates(&self.target.form)
    }

    fn packets(&self) -> u64 {
        match self.shape {
            SharedShape::Packet | SharedShape::Packed { .. } | SharedShape::Body => 1,
            SharedShape::Run(_) => record_packets(&self.source).count() as u64,
        }
    }

    pub(crate) fn make_at_once(&mut self, transform: &mut T, maker: &mut FrameMaker<T>) {
        let FrameMaker { buffers, encoder } = maker;
        self.made = self.make(&self.source, Some(transform), buffers, encoder);
    }

    fn make(
        &self,
        unpacked: &[u8],
        transform: Option<&mut T>,
        buffers: &mut FrameBuffers<T>,
        encoder: &mut PacketEncoder,
    ) -> Option<Result<MadeForm<T::Tally>, FrameError>> {
        if self.translates() {
            let transform = transform?;
            let before = transform.tally();
            let made = self.translate(unpacked, transform, &before, buffers, encoder);
            transform.set_tally(&before);
            return made;
        }
        let packets = match self.shape {
            SharedShape::Packet | SharedShape::Packed { .. } => Packets::One(unpacked),
            SharedShape::Run(_) => Packets::Records(unpacked),
            SharedShape::Body => return Some(encoder.deflate_body(unpacked).map(MadeForm::Body)),
        };
        self.frame(encoder, packets, T::Tally::default())
    }

    fn settle(mut self, frames: &mut SharedFrames<T>) -> u64 {
        let (state, packets) = match self.made.take() {
            Some(Ok(made)) => (FormState::Ready(made), self.packets()),
            Some(Err(_)) => (FormState::Failed, 0),
            None => (FormState::Refused, 0),
        };
        let is_shared = frames.settle(&self.source, &self.target, state);
        if is_shared { packets } else { 0 }
    }

    fn translate(
        &self,
        unpacked: &[u8],
        transform: &mut T,
        before: &T::Tally,
        buffers: &mut FrameBuffers<T>,
        encoder: &mut PacketEncoder,
    ) -> Option<Result<MadeForm<T::Tally>, FrameError>> {
        let records;
        let packets = match self.shape {
            SharedShape::Packet | SharedShape::Packed { .. } => {
                let (translated, output) = buffers
                    .translate_packet(transform, unpacked, Subjects::Any)
                    .ok()?;
                Packets::One(only_packet(translated, output)?)
            }
            SharedShape::Run(subjects) => {
                if subjects == Subjects::Any {
                    common_id(Packets::Records(&self.source).iter())?;
                }
                records = buffers
                    .translate_records(transform, self.source.clone(), subjects)
                    .ok()?;
                Packets::Records(&records)
            }
            SharedShape::Body => return None,
        };
        self.frame(encoder, packets, transform.tally_since(before))
    }

    fn frame(
        &self,
        encoder: &mut PacketEncoder,
        packets: Packets<'_>,
        change: T::Tally,
    ) -> Option<Result<MadeForm<T::Tally>, FrameError>> {
        let ids = match self.shape {
            SharedShape::Run(Subjects::Introduced) => ids_of_each(packets)?,
            _ => FrameIds::Same(common_id(packets.iter())?),
        };
        let is_fact = |packet: &&[u8]| packet_id(packet).is_some_and(|id| id < 0);
        let mut facts = BytesMut::new();
        for fact in packets.iter().filter(is_fact) {
            write_raw_record(&mut facts, fact).ok()?;
        }
        let mut count = 0u32;
        let mut wire = packets.iter().filter(|packet| !is_fact(packet));
        let encoded = wire.try_for_each(|packet| {
            count = count.saturating_add(1);
            encoder.append_encoded(packet, self.target.compression)
        });
        let frames = Bytes::copy_from_slice(encoder.framed());
        encoder.clear();
        Some(encoded.map(|()| {
            MadeForm::Frames(FoundFrame {
                facts: facts.freeze(),
                frames,
                ids,
                count,
                change,
            })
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

impl<T: FrameTransform> FrameMaker<T> {
    pub fn release_compressor(&mut self) {
        self.encoder.release_compressor();
    }
}

pub struct FrameTask<T: FrameTransform> {
    first: FrameJob<T>,
    others: Vec<FrameJob<T>>,
    planned: Instant,
}

impl<T: FrameTransform> FrameTask<T> {
    fn of(first: FrameJob<T>) -> Self {
        Self {
            first,
            others: Vec::new(),
            planned: Instant::now(),
        }
    }

    fn joins(&mut self, job: FrameJob<T>) -> Option<FrameJob<T>> {
        if PacketKey::of(&self.first.source) == PacketKey::of(&job.source) {
            self.others.push(job);
            return None;
        }
        Some(job)
    }

    fn forms(&self) -> impl Iterator<Item = &FrameJob<T>> {
        iter::once(&self.first).chain(&self.others)
    }

    pub fn transforms(&mut self) -> impl Iterator<Item = (u64, &mut Option<T>)> {
        let forms = iter::once(&mut self.first).chain(&mut self.others);
        let translating = forms.filter(|form| form.translates());
        translating.map(|form| (form.lender, &mut form.transform))
    }

    #[must_use]
    pub fn source(&self) -> &Bytes {
        &self.first.source
    }

    #[must_use]
    pub fn run(mut self) -> MadeFrames<T> {
        let started = Instant::now();
        self.make();
        MadeFrames {
            run: started.elapsed(),
            wait: started.saturating_duration_since(self.planned),
            task: self,
        }
    }

    fn make(&mut self) {
        let mut unpacker = PacketUnpacker::default();
        let FrameMaker {
            mut buffers,
            mut encoder,
        } = FrameMaker::default();
        let source = self.first.source.clone();
        let unpacked = match self.first.shape {
            SharedShape::Packed { packed_at } => unpacker.unpack(&source, packed_at),
            SharedShape::Packet | SharedShape::Run(_) | SharedShape::Body => Ok(&source[..]),
        };
        for form in iter::once(&mut self.first).chain(&mut self.others) {
            let mut transform = form.transform.take();
            form.made = match unpacked {
                Ok(unpacked) => form.make(unpacked, transform.as_mut(), &mut buffers, &mut encoder),
                Err(error) => Some(Err(error)),
            };
        }
    }
}

pub struct MadeFrames<T: FrameTransform> {
    task: FrameTask<T>,
    pub run: Duration,
    pub wait: Duration,
}

impl<T: FrameTransform> MadeFrames<T> {
    #[must_use]
    pub fn count(&self) -> usize {
        self.task.forms().count()
    }

    pub fn settle(self, frames: &mut SharedFrames<T>) -> u64 {
        let forms = iter::once(self.task.first).chain(self.task.others);
        let packets = forms.map(|form| form.settle(frames));
        packets.fold(0, u64::saturating_add)
    }
}

pub struct FrameJobs<T: FrameTransform> {
    at_once: Vec<FrameJob<T>>,
    tasks: Vec<FrameTask<T>>,
}

impl<T: FrameTransform> Default for FrameJobs<T> {
    fn default() -> Self {
        Self {
            at_once: Vec::new(),
            tasks: Vec::new(),
        }
    }
}

impl<T: FrameTransform> FrameJobs<T> {
    pub fn plan(&mut self, frames: &mut SharedFrames<T>) {
        for wanted in frames.wanted() {
            let job = FrameJob::of(&wanted);
            if !wanted.compresses() {
                self.at_once.push(job);
                continue;
            }
            let job = match self.tasks.last_mut() {
                Some(task) => task.joins(job),
                None => Some(job),
            };
            if let Some(job) = job {
                self.tasks.push(FrameTask::of(job));
            }
        }
        for form in self.tasks.iter().flat_map(FrameTask::forms) {
            frames.settle(&form.source, &form.target, FormState::Making);
        }
    }

    pub fn at_once(&mut self) -> impl Iterator<Item = &mut FrameJob<T>> {
        self.at_once.iter_mut()
    }

    pub fn settle(&mut self, frames: &mut SharedFrames<T>) -> u64 {
        let packets = self.at_once.drain(..).map(|job| job.settle(frames));
        packets.fold(0, u64::saturating_add)
    }

    pub fn tasks(&mut self) -> impl Iterator<Item = FrameTask<T>> {
        self.tasks.drain(..)
    }
}
