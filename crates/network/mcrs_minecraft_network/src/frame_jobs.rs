use bytes::Bytes;
use mcrs_minecraft_protocol::PacketEncoder;
use mcrs_minecraft_protocol::frame::{FrameTransform, Translated};

use crate::outbound::{FrameBuffers, TransformLoan, only_packet, run_change};
use crate::shared_frames::{
    FrameTarget, LoneBudget, MadeFrame, Packets, SharedFrames, SharedOutput, SharedShape,
    WantedFrame, common_id, frame_output,
};

const MIN_PLAN_BYTES: usize = 32 * 1024;

const MIN_LOAN_BYTES: usize = 8 * 1024;

const LOANS_PER_LANE: usize = 2;

struct FrameJob<T: FrameTransform> {
    source: Bytes,
    target: FrameTarget<T::SharedForm>,
    made: Option<MadeFrame<T::Tally>>,
    shape: JobShape,
}

#[derive(Clone, Copy)]
enum JobShape {
    Packet,
    Run,
}

impl JobShape {
    fn packets(self, source: &[u8]) -> Packets<'_> {
        match self {
            Self::Packet => Packets::One(source),
            Self::Run => Packets::Records(source),
        }
    }
}

impl<T: FrameTransform> FrameJob<T> {
    fn of(wanted: &WantedFrame<'_, T::SharedForm>) -> Option<Self> {
        let WantedFrame { source, target, .. } = *wanted;
        let shape = match wanted.shape {
            SharedShape::Packet => JobShape::Packet,
            SharedShape::Run => JobShape::Run,
            SharedShape::Body => return None,
        };
        let has_work = T::translates(&target.form)
            || shape
                .packets(source)
                .iter()
                .any(|packet| target.compression.compresses(packet.len()));
        has_work.then(|| Self {
            source: source.clone(),
            target: target.clone(),
            made: None,
            shape,
        })
    }

    fn expected(&self) -> Translated {
        if T::translates(&self.target.form) {
            Translated::Written
        } else {
            Translated::Unchanged
        }
    }

    fn suits(&self, form_of: impl Fn(&[u8]) -> Option<T::SharedForm>) -> bool {
        let first = self.shape.packets(&self.source).iter().next();
        let form = first.and_then(form_of);
        form.as_ref() == Some(&self.target.form)
    }

    fn run(
        &mut self,
        transform: &mut T,
        buffers: &mut FrameBuffers<T>,
        encoder: &mut PacketEncoder,
    ) {
        let before = transform.tally();
        self.made = self.make(transform, &before, buffers, encoder);
        transform.set_tally(&before);
    }

    fn make(
        &self,
        transform: &mut T,
        before: &T::Tally,
        buffers: &mut FrameBuffers<T>,
        encoder: &mut PacketEncoder,
    ) -> Option<MadeFrame<T::Tally>> {
        let records;
        let (packets, translated) = match self.shape {
            JobShape::Packet => {
                let (translated, output) =
                    buffers.translate_packet(transform, &self.source).ok()?;
                (Packets::One(only_packet(translated, output)?), translated)
            }
            JobShape::Run => {
                common_id(Packets::Records(&self.source).iter())?;
                records = buffers
                    .translate_records(transform, self.source.clone())
                    .ok()?;
                (
                    Packets::Records(&records),
                    run_change(&self.source, &records),
                )
            }
        };
        let id = common_id(packets.iter())?;
        let output = SharedOutput::<T> {
            packets,
            translated,
            change: transform.tally_since(before),
        };
        let found = frame_output(encoder, self.target.compression, id, &output).ok()?;
        Some(MadeFrame { found, translated })
    }
}

struct LaneLoan<T> {
    loan: TransformLoan<T>,
    jobs: usize,
}

pub struct FrameLane<T: FrameTransform> {
    loans: Vec<LaneLoan<T>>,
    jobs: Vec<FrameJob<T>>,
    bytes: usize,
    buffers: FrameBuffers<T>,
    encoder: PacketEncoder,
}

impl<T: FrameTransform> Default for FrameLane<T> {
    fn default() -> Self {
        Self {
            loans: Vec::new(),
            jobs: Vec::new(),
            bytes: 0,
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

    pub fn run(&mut self) {
        let Self {
            loans,
            jobs,
            buffers,
            encoder,
            ..
        } = self;
        let mut jobs = jobs.iter_mut();
        for LaneLoan { loan, jobs: count } in loans {
            for job in jobs.by_ref().take(*count) {
                job.run(&mut loan.transform, buffers, encoder);
            }
        }
    }
}

pub(crate) struct AssignedJobs<'a, T: FrameTransform> {
    lane: &'a mut FrameLane<T>,
    jobs: usize,
}

impl<T: FrameTransform> AssignedJobs<'_, T> {
    pub(crate) fn lend(self, loan: TransformLoan<T>) {
        self.lane.loans.push(LaneLoan {
            loan,
            jobs: self.jobs,
        });
    }
}

pub struct FrameJobs<T: FrameTransform> {
    waiting: Vec<FrameJob<T>>,
    loan_bytes: usize,
}

impl<T: FrameTransform> Default for FrameJobs<T> {
    fn default() -> Self {
        Self {
            waiting: Vec::new(),
            loan_bytes: 0,
        }
    }
}

impl<T: FrameTransform> FrameJobs<T> {
    pub fn plan(&mut self, frames: &SharedFrames<T>, lanes: usize) -> bool {
        let mut lone = LoneBudget::default();
        self.waiting.extend(frames.wanted().filter_map(|wanted| {
            let job = FrameJob::of(&wanted)?;
            lone.admits(wanted.source, wanted.recipients, job.expected())
                .then_some(job)
        }));
        let bytes = self
            .waiting
            .iter()
            .fold(0usize, |bytes, job| bytes.saturating_add(job.source.len()));
        if lanes < 2 || self.waiting.len() < 2 || bytes < MIN_PLAN_BYTES {
            self.waiting.clear();
            return false;
        }
        self.loan_bytes = (bytes / lanes.saturating_mul(LOANS_PER_LANE)).max(MIN_LOAN_BYTES);
        true
    }

    #[must_use]
    pub fn awaits_lender(&self) -> bool {
        !self.waiting.is_empty()
    }

    pub(crate) fn assign<'a>(
        &mut self,
        lanes: &'a mut [FrameLane<T>],
        form_of: impl Fn(&[u8]) -> Option<T::SharedForm>,
    ) -> Option<AssignedJobs<'a, T>> {
        let lane = lanes.iter_mut().min_by_key(|lane| lane.bytes)?;
        let held = lane.jobs.len();
        let mut bytes = 0usize;
        let suited = self.waiting.extract_if(.., |job| {
            let taken = bytes < self.loan_bytes && job.suits(&form_of);
            if taken {
                bytes = bytes.saturating_add(job.source.len());
            }
            taken
        });
        lane.jobs.extend(suited);
        lane.bytes = lane.bytes.saturating_add(bytes);
        let jobs = lane.jobs.len().saturating_sub(held);
        (jobs > 0).then_some(AssignedJobs { lane, jobs })
    }

    pub fn finish(
        &mut self,
        lanes: &mut [FrameLane<T>],
        frames: &mut SharedFrames<T>,
        mut give_back: impl FnMut(TransformLoan<T>),
    ) {
        self.waiting.clear();
        for lane in lanes {
            lane.bytes = 0;
            for lent in lane.loans.drain(..) {
                give_back(lent.loan);
            }
            for job in lane.jobs.drain(..) {
                if let Some(made) = job.made {
                    frames.prepare(&job.source, &job.target, made);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_protocol::CompressionThreshold;
    use mcrs_minecraft_protocol::frame::{Identity, PacketLife};

    use super::*;

    #[test]
    fn a_plan_over_the_threshold_prepares_each_frame_for_one_claim() {
        let target = FrameTarget {
            form: (),
            compression: CompressionThreshold(256),
        };
        for (packets, len, planned) in [
            (2, MIN_PLAN_BYTES / 2, true),
            (2, MIN_PLAN_BYTES / 2 - 1, false),
            (1, MIN_PLAN_BYTES, false),
        ] {
            let packets: Vec<Bytes> = (0..packets).map(|id| vec![id; len].into()).collect();
            let mut frames = SharedFrames::<Identity>::default();
            for packet in packets.iter().chain(&packets) {
                let life = PacketLife::Dispatch;
                frames.add_recipient(packet, SharedShape::Packet, life, target.clone());
            }

            let mut jobs = FrameJobs::default();
            let mut lanes = [FrameLane::default(), FrameLane::default()];
            assert_eq!(jobs.plan(&frames, lanes.len()), planned, "{len}");
            for lender in 0..2 {
                if let Some(assigned) = jobs.assign(&mut lanes, |_| Some(())) {
                    assigned.lend(TransformLoan {
                        lender,
                        transform: Identity,
                    });
                }
            }
            assert!(!jobs.awaits_lender());
            lanes.iter_mut().for_each(FrameLane::run);
            let mut returned = Vec::new();
            jobs.finish(&mut lanes, &mut frames, |loan| {
                returned.push(loan.lender);
            });

            assert_eq!(returned, if planned { vec![0, 1] } else { vec![] });
            for packet in &packets {
                let claims = [(); 2].map(|()| frames.claim(packet, &target).is_some());
                assert_eq!(claims, [planned, false], "{len}");
            }
        }
    }
}
