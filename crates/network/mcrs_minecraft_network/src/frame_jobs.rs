use bytes::{BufMut, Bytes, BytesMut};
use mcrs_minecraft_protocol::frame::{FrameError, FrameTransform, Subjects};
use mcrs_minecraft_protocol::{Encode, PacketEncoder, PacketUnpacker, VarInt};
use mcrs_minecraft_protocol::{record_packets, write_raw_record};

use crate::frame_output::{FrameIds, packet_id};
use crate::outbound::{FrameBuffers, only_packet};
use crate::shared_frames::{
    FoundFrame, FrameTarget, LoneBudget, MadeForm, PacketKey, Packets, SharedFrames, SharedShape,
    WantedFrame, common_id,
};

const MIN_PARALLEL_COST: usize = 32 * 1024;

const FIXED_JOB_COST: usize = 64;

struct FrameJob<T: FrameTransform> {
    source: Bytes,
    target: FrameTarget<T::SharedForm>,
    shape: SharedShape,
    lender: Option<u64>,
    transform: Option<T>,
    made: Option<Result<MadeForm<T::Tally>, FrameError>>,
}

impl<T: FrameTransform> FrameJob<T> {
    fn of(wanted: &WantedFrame<'_, T::SharedForm>) -> Self {
        let translates = T::translates(&wanted.target.form);
        Self {
            source: wanted.source.clone(),
            target: wanted.target.clone(),
            shape: wanted.shape,
            lender: translates.then_some(wanted.lender),
            transform: None,
            made: None,
        }
    }

    fn source_len(&self) -> usize {
        match self.shape {
            SharedShape::Packed { unpacked_len, .. } => unpacked_len,
            SharedShape::Packet | SharedShape::Run(_) | SharedShape::Body => self.source.len(),
        }
    }

    fn cost(&self) -> usize {
        self.source_len().saturating_add(FIXED_JOB_COST)
    }

    fn packets(&self) -> u64 {
        match self.shape {
            SharedShape::Packet | SharedShape::Packed { .. } | SharedShape::Body => 1,
            SharedShape::Run(_) => record_packets(&self.source).count() as u64,
        }
    }

    fn has_source_of(&self, other: &Self) -> bool {
        PacketKey::of(&self.source) == PacketKey::of(&other.source)
    }

    fn make(
        &self,
        unpacked: &[u8],
        transform: Option<&mut T>,
        buffers: &mut FrameBuffers<T>,
        encoder: &mut PacketEncoder,
    ) -> Option<Result<MadeForm<T::Tally>, FrameError>> {
        if let Some(transform) = transform {
            let before = transform.tally();
            let made = self.translate(unpacked, transform, &before, buffers, encoder);
            transform.set_tally(&before);
            return made;
        }
        if self.lender.is_some() {
            return None;
        }
        let packets = match self.shape {
            SharedShape::Packet | SharedShape::Packed { .. } => Packets::One(unpacked),
            SharedShape::Run(_) => Packets::Records(unpacked),
            SharedShape::Body => return Some(encoder.deflate_body(unpacked).map(MadeForm::Body)),
        };
        self.frame(encoder, packets, T::Tally::default())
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

fn make_forms<T: FrameTransform>(
    forms: &mut [FrameJob<T>],
    unpacker: &mut PacketUnpacker,
    buffers: &mut FrameBuffers<T>,
    encoder: &mut PacketEncoder,
) {
    let Some(first) = forms.first() else {
        return;
    };
    let source = first.source.clone();
    let unpacked = match first.shape {
        SharedShape::Packed { packed_at, .. } => unpacker.unpack(&source, packed_at),
        SharedShape::Packet | SharedShape::Run(_) | SharedShape::Body => Ok(&source[..]),
    };
    for form in forms {
        let mut transform = form.transform.take();
        form.made = match unpacked {
            Ok(unpacked) => form.make(unpacked, transform.as_mut(), buffers, encoder),
            Err(error) => Some(Err(error)),
        };
    }
}

fn ids_of_each(packets: Packets<'_>) -> Option<FrameIds> {
    let mut ids = BytesMut::new();
    for id in packets.iter().filter_map(packet_id).filter(|id| *id >= 0) {
        VarInt(id).encode((&mut ids).writer()).ok()?;
    }
    Some(FrameIds::Each(ids.freeze()))
}

pub struct FrameLane<T: FrameTransform> {
    jobs: Vec<FrameJob<T>>,
    cost: usize,
    buffers: FrameBuffers<T>,
    encoder: PacketEncoder,
}

impl<T: FrameTransform> Default for FrameLane<T> {
    fn default() -> Self {
        Self {
            jobs: Vec::new(),
            cost: 0,
            buffers: FrameBuffers::default(),
            encoder: PacketEncoder::default(),
        }
    }
}

impl<T: FrameTransform> FrameLane<T> {
    #[must_use]
    pub fn has_jobs(&self) -> bool {
        !self.jobs.is_empty()
    }

    fn push(&mut self, job: FrameJob<T>) {
        self.cost = self.cost.saturating_add(job.cost());
        self.jobs.push(job);
    }

    pub fn transforms(&mut self) -> impl Iterator<Item = (u64, &mut Option<T>)> {
        let jobs = self.jobs.iter_mut();
        jobs.filter_map(|job| Some((job.lender?, &mut job.transform)))
    }

    pub fn run(&mut self) {
        let mut unpacker = PacketUnpacker::default();
        for forms in self.jobs.chunk_by_mut(FrameJob::has_source_of) {
            make_forms(forms, &mut unpacker, &mut self.buffers, &mut self.encoder);
        }
    }

    pub fn finish(&mut self, frames: &mut SharedFrames<T>) -> u64 {
        self.cost = 0;
        let mut packets = 0u64;
        for mut job in self.jobs.drain(..) {
            let Some(made) = job.made.take() else {
                continue;
            };
            if made.is_ok() {
                packets = packets.saturating_add(job.packets());
            }
            frames.hold(&job.source, &job.target, made);
        }
        packets
    }
}

pub struct FrameJobs<T: FrameTransform> {
    waiting: Vec<FrameJob<T>>,
}

impl<T: FrameTransform> Default for FrameJobs<T> {
    fn default() -> Self {
        Self {
            waiting: Vec::new(),
        }
    }
}

impl<T: FrameTransform> FrameJobs<T> {
    pub fn plan(&mut self, frames: &SharedFrames<T>, lanes: &mut [FrameLane<T>]) {
        let mut lone = LoneBudget::default();
        self.waiting.extend(frames.wanted().filter_map(|wanted| {
            let job = FrameJob::of(&wanted);
            let is_shared = job.lender.is_none() && wanted.recipients >= 2;
            (matches!(wanted.shape, SharedShape::Body)
                || is_shared
                || lone.admits(job.source_len(), wanted.recipients))
            .then_some(job)
        }));
        let cost = self
            .waiting
            .iter()
            .fold(0usize, |cost, job| cost.saturating_add(job.cost()));
        let is_small = self.waiting.len() < 2 || cost < MIN_PARALLEL_COST;
        let used = if is_small { 1 } else { lanes.len() };
        let mut jobs = self.waiting.drain(..).peekable();
        while let Some(first) = jobs.next() {
            let Some(lane) = lightest(lanes, used) else {
                return;
            };
            let key = PacketKey::of(&first.source);
            lane.push(first);
            while let Some(form) = jobs.next_if(|form| PacketKey::of(&form.source) == key) {
                lane.push(form);
            }
        }
    }
}

fn lightest<T: FrameTransform>(
    lanes: &mut [FrameLane<T>],
    used: usize,
) -> Option<&mut FrameLane<T>> {
    let lanes = lanes.iter_mut().take(used);
    lanes.min_by_key(|lane| lane.cost)
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_protocol::CompressionThreshold;
    use mcrs_minecraft_protocol::frame::{Identity, PacketLife};

    use super::*;
    use crate::shared_frames::Recipients;

    #[test]
    fn a_plan_over_the_threshold_makes_the_frames_on_two_lanes() {
        let target = FrameTarget {
            form: (),
            compression: CompressionThreshold(256),
        };
        let half = MIN_PARALLEL_COST / 2 - FIXED_JOB_COST;
        for (packets, len, lanes_used) in [
            (2, half, [true, true]),
            (2, half - 1, [true, false]),
            (1, MIN_PARALLEL_COST, [true, false]),
        ] {
            let packets: Vec<Bytes> = (0..packets).map(|id| vec![id; len].into()).collect();
            let mut frames = SharedFrames::<Identity>::default();
            let mut recipients = Recipients::default();
            for packet in packets.iter().chain(&packets) {
                recipients.add(
                    packet,
                    SharedShape::Packet,
                    PacketLife::Dispatch,
                    target.clone(),
                );
            }
            frames.count(&mut recipients);

            let mut lanes = [FrameLane::default(), FrameLane::default()];
            FrameJobs::default().plan(&frames, &mut lanes);
            assert_eq!(
                lanes.each_ref().map(FrameLane::has_jobs),
                lanes_used,
                "{len}"
            );
            lanes.iter_mut().for_each(FrameLane::run);
            let made: u64 = lanes.iter_mut().map(|lane| lane.finish(&mut frames)).sum();

            assert_eq!(made, packets.len() as u64, "{len}");
            assert_eq!(frames.size().frames, packets.len(), "{len}");
        }
    }
}
