use bytes::{BufMut, Bytes, BytesMut};
use mcrs_minecraft_protocol::frame::{FrameError, FrameTransform, Subjects};
use mcrs_minecraft_protocol::{Encode, PacketEncoder, PacketUnpacker, VarInt};
use mcrs_minecraft_protocol::{record_packets, write_raw_record};

use crate::frame_output::{FrameIds, packet_id};
use crate::outbound::{FrameBuffers, TransformLoan, only_packet};
use crate::shared_frames::{
    FoundFrame, FrameTarget, LoneBudget, MadeForm, Packets, SharedFrames, SharedShape, WantedFrame,
    common_id,
};

const MIN_PARALLEL_COST: usize = 32 * 1024;

const FIXED_JOB_COST: usize = 64;

struct FrameJob<T: FrameTransform> {
    source: Bytes,
    target: FrameTarget<T::SharedForm>,
    shape: SharedShape,
    lender: Option<u64>,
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

    fn run(&mut self, unpacker: &mut PacketUnpacker, encoder: &mut PacketEncoder) {
        let packets = match self.shape {
            SharedShape::Packet => Packets::One(&self.source),
            SharedShape::Packed { packed_at, .. } => {
                match unpacker.unpack(&self.source, packed_at) {
                    Ok(packet) => Packets::One(packet),
                    Err(error) => {
                        self.made = Some(Err(error));
                        return;
                    }
                }
            }
            SharedShape::Run(_) => Packets::Records(&self.source),
            SharedShape::Body => {
                self.made = Some(encoder.deflate_body(&self.source).map(MadeForm::Body));
                return;
            }
        };
        self.made = self.frame(encoder, packets, T::Tally::default());
    }

    fn run_translated(
        &mut self,
        transform: &mut T,
        buffers: &mut FrameBuffers<T>,
        unpacker: &mut PacketUnpacker,
        encoder: &mut PacketEncoder,
    ) {
        let form = match &self.shape {
            SharedShape::Packet | SharedShape::Body => transform.shared_form(&self.source),
            SharedShape::Packed { head, .. } => transform.shared_form(head),
            SharedShape::Run(subjects) => transform.run_form(&self.source, *subjects),
        };
        if form.as_ref() != Some(&self.target.form) {
            return;
        }
        let before = transform.tally();
        self.made = self.translate(transform, &before, buffers, unpacker, encoder);
        transform.set_tally(&before);
    }

    fn translate(
        &self,
        transform: &mut T,
        before: &T::Tally,
        buffers: &mut FrameBuffers<T>,
        unpacker: &mut PacketUnpacker,
        encoder: &mut PacketEncoder,
    ) -> Option<Result<MadeForm<T::Tally>, FrameError>> {
        let records;
        let packets = match self.shape {
            SharedShape::Packet => {
                let (translated, output) = buffers
                    .translate_packet(transform, &self.source, Subjects::Any)
                    .ok()?;
                Packets::One(only_packet(translated, output)?)
            }
            SharedShape::Packed { packed_at, .. } => {
                let packet = unpacker.unpack(&self.source, packed_at).ok()?;
                let (translated, output) = buffers
                    .translate_packet(transform, packet, Subjects::Any)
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

pub struct FrameLane<T: FrameTransform> {
    jobs: Vec<FrameJob<T>>,
    loans: Vec<TransformLoan<T>>,
    cost: usize,
    buffers: FrameBuffers<T>,
    encoder: PacketEncoder,
}

impl<T: FrameTransform> Default for FrameLane<T> {
    fn default() -> Self {
        Self {
            jobs: Vec::new(),
            loans: Vec::new(),
            cost: 0,
            buffers: FrameBuffers::default(),
            encoder: PacketEncoder::default(),
        }
    }
}

impl<T: FrameTransform + Default> FrameLane<T> {
    #[must_use]
    pub fn has_jobs(&self) -> bool {
        !self.jobs.is_empty()
    }

    pub fn loans(&mut self) -> impl Iterator<Item = &mut TransformLoan<T>> {
        self.loans.iter_mut()
    }

    fn push(&mut self, job: FrameJob<T>) {
        self.cost = self.cost.saturating_add(job.cost());
        if let Some(lender) = job.lender {
            match self.loans.last_mut() {
                Some(loan) if loan.lender == lender => loan.jobs = loan.jobs.saturating_add(1),
                _ => self.loans.push(TransformLoan::of(lender)),
            }
        }
        self.jobs.push(job);
    }

    pub fn run(&mut self) {
        let Self {
            jobs,
            loans,
            buffers,
            encoder,
            ..
        } = self;
        let mut unpacker = PacketUnpacker::default();
        let untranslated = jobs.partition_point(|job| job.lender.is_none());
        let mut jobs = jobs.iter_mut();
        for job in jobs.by_ref().take(untranslated) {
            job.run(&mut unpacker, encoder);
        }
        for loan in loans {
            for job in jobs.by_ref().take(loan.jobs) {
                job.run_translated(&mut loan.transform, buffers, &mut unpacker, encoder);
            }
        }
    }

    pub fn finish(&mut self, frames: &mut SharedFrames<T>) -> u64 {
        self.cost = 0;
        self.loans.clear();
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

impl<T: FrameTransform + Default> FrameJobs<T> {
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
        self.waiting.sort_unstable_by_key(|job| job.lender);
        let mut last = None;
        for job in self.waiting.drain(..) {
            let borrowed = job
                .lender
                .and(last)
                .filter(|&(lender, _)| lender == job.lender);
            let index = match borrowed {
                Some((_, index)) => Some(index),
                None => lightest(lanes, used),
            };
            let Some(index) = index else {
                return;
            };
            last = Some((job.lender, index));
            if let Some(lane) = lanes.get_mut(index) {
                lane.push(job);
            }
        }
    }
}

fn lightest<T: FrameTransform>(lanes: &[FrameLane<T>], used: usize) -> Option<usize> {
    let lanes = lanes.iter().take(used).enumerate();
    lanes
        .min_by_key(|(_, lane)| lane.cost)
        .map(|(index, _)| index)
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
