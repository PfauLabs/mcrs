use std::collections::VecDeque;
use std::mem;

use bytes::Bytes;
use mcrs_minecraft_protocol::frame::{
    DeflatedBody, FrameTransform, Identity, PacketLife, Subjects,
};
use mcrs_minecraft_protocol::{CompressionThreshold, record_packets};
use rustc_hash::FxHashMap;

use crate::frame_jobs::{MadeFrames, PlannedForm, PlannedForms};
use crate::frame_output::{FrameIds, POOLED_SOURCE_BYTES, packet_id};
use crate::session_end::EndReason;

const KEPT_CHECKS_PER_DISPATCH: usize = 64;
const IDLE_TICKS: u32 = 1200;
const MIN_LONE_BYTES_KEPT: usize = 1024;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct SharedFrames<T: FrameTransform = Identity> {
    packets: FxHashMap<PacketKey, SharedPacket<T>>,
    dispatched: Vec<PacketKey>,
    kept: VecDeque<PacketKey>,
    passing: Vec<PacketKey>,
    turn: u32,
    made: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use = "a packet that waits for its frame is not in the queue"]
pub enum SharedAppend {
    Appended(FrameUse),
    Waits,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameUse {
    Unframed,
    Framed,
    Failed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SharedFramesSize {
    pub packets: usize,
    pub packet_bytes: usize,
    pub frames: usize,
    pub frame_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PacketKey {
    address: usize,
    len: usize,
}

impl PacketKey {
    #[must_use]
    pub fn of(packet: &Bytes) -> Self {
        Self {
            address: packet.as_ptr().addr(),
            len: packet.len(),
        }
    }
}

struct SharedPacket<T: FrameTransform> {
    packet: Bytes,
    shape: SharedShape,
    life: PacketLife,
    kept: bool,
    used: u32,
    forms: Vec<FormFrame<T>>,
}

impl<T: FrameTransform> SharedPacket<T> {
    fn is_over(&self, turn: u32) -> bool {
        let is_idle = || turn.wrapping_sub(self.used) > IDLE_TICKS;
        let is_making = || {
            let mut forms = self.forms.iter();
            forms.any(|form| matches!(form.state, FormState::Making))
        };
        (self.packet.is_unique() || (self.life == PacketLife::Dispatch && is_idle()))
            && !is_making()
    }

    fn is_worth_keeping(&self) -> bool {
        self.life == PacketLife::Held
            || self.packet.len() >= MIN_LONE_BYTES_KEPT
            || self.forms.iter().any(|form| form.recipients > 1)
    }
}

struct FormFrame<T: FrameTransform> {
    target: FrameTarget<T::SharedForm>,
    recipients: usize,
    recipients_in_dispatch: usize,
    lender: u64,
    state: FormState<T::Tally>,
}

impl<T: FrameTransform> FormFrame<T> {
    fn is_failed(&self) -> bool {
        matches!(self.state, FormState::Ended(Err(_)))
    }

    fn is_lone_frame(&self) -> bool {
        self.recipients == 1 && matches!(self.state, FormState::Ended(Ok(_)))
    }
}

pub(crate) enum FormState<Tally> {
    Unmade,
    Making,
    Ended(FormEnd<Tally>),
}

pub(crate) type FormEnd<Tally> = Result<MadeForm<Tally>, NoFrame>;

#[derive(Clone, Copy)]
pub(crate) enum NoFrame {
    Refused,
    Failed(EndReason),
}

pub(crate) enum MadeForm<Tally> {
    Frames(FoundFrame<Tally>),
    Body(DeflatedBody),
}

#[derive(Clone, PartialEq)]
pub(crate) struct FrameTarget<Form> {
    pub(crate) form: Form,
    pub(crate) compression: CompressionThreshold,
}

pub(crate) struct FoundFrame<Tally> {
    pub(crate) facts: Bytes,
    pub(crate) frames: Bytes,
    pub(crate) ids: FrameIds,
    pub(crate) count: u32,
    pub(crate) change: Tally,
}

pub(crate) struct WantedFrame<Form> {
    pub(crate) source: Bytes,
    pub(crate) shape: SharedShape,
    pub(crate) target: FrameTarget<Form>,
    pub(crate) lender: u64,
}

impl<Form> WantedFrame<Form> {
    pub(crate) fn is_large(&self) -> bool {
        let packets = match self.shape {
            SharedShape::Packed { .. } | SharedShape::Body => return true,
            SharedShape::Packet => Packets::One(&self.source),
            SharedShape::Run(_) => Packets::Records(&self.source),
        };
        self.source.len() >= POOLED_SOURCE_BYTES || packets.compress(self.target.compression)
    }
}

#[derive(Clone, Copy)]
pub(crate) enum SharedShape {
    Packet,
    Packed { packed_at: CompressionThreshold },
    Run(Subjects),
    Body,
}

#[derive(Clone, Copy)]
pub(crate) enum Packets<'a> {
    One(&'a [u8]),
    Records(&'a [u8]),
}

impl<'a> Packets<'a> {
    pub(crate) fn iter(self) -> impl Iterator<Item = &'a [u8]> {
        let (one, records) = match self {
            Self::One(packet) => (Some(packet), &[][..]),
            Self::Records(records) => (None, records),
        };
        one.into_iter().chain(record_packets(records).flatten())
    }

    pub(crate) fn compress(self, compression: CompressionThreshold) -> bool {
        self.iter()
            .any(|packet| compression.compresses(packet.len()))
    }
}

impl<T: FrameTransform> Default for SharedFrames<T> {
    fn default() -> Self {
        Self {
            packets: FxHashMap::default(),
            dispatched: Vec::new(),
            kept: VecDeque::new(),
            passing: Vec::new(),
            turn: 0,
            made: 0,
        }
    }
}

impl<T: FrameTransform> SharedFrames<T> {
    pub fn count(&mut self, recipients: &mut Recipients<T>) {
        for counted in recipients.drain() {
            self.add_recipients(counted);
        }
    }

    fn add_recipients(&mut self, counted: CountedForm<T::SharedForm>) {
        let CountedForm {
            packet,
            shape,
            life,
            target,
            count,
            lender,
            ..
        } = counted;
        let key = PacketKey::of(&packet);
        let turn = self.turn;
        let entry = self.packets.entry(key).or_insert_with(|| SharedPacket {
            packet,
            shape,
            life,
            kept: false,
            used: turn,
            forms: Vec::new(),
        });
        entry.used = turn;
        if entry
            .forms
            .iter()
            .all(|form| form.recipients_in_dispatch == 0)
        {
            self.dispatched.push(key);
        }
        match entry.forms.iter_mut().find(|form| form.target == target) {
            Some(form) => {
                if form.recipients_in_dispatch == 0 {
                    form.lender = lender;
                }
                form.recipients = form.recipients.saturating_add(count);
                form.recipients_in_dispatch = form.recipients_in_dispatch.saturating_add(count);
            }
            None => entry.forms.push(FormFrame {
                target,
                recipients: count,
                recipients_in_dispatch: count,
                lender,
                state: FormState::Unmade,
            }),
        }
    }

    #[must_use]
    pub fn size(&self) -> SharedFramesSize {
        let mut size = SharedFramesSize::default();
        for entry in self.packets.values() {
            size.packets = size.packets.saturating_add(1);
            size.packet_bytes = size.packet_bytes.saturating_add(entry.packet.len());
            for form in &entry.forms {
                let FormState::Ended(Ok(MadeForm::Frames(made))) = &form.state else {
                    continue;
                };
                size.frames = size.frames.saturating_add(1);
                let ids = match &made.ids {
                    FrameIds::Same(_) => 0,
                    FrameIds::Each(ids) => ids.len(),
                };
                size.frame_bytes = [made.facts.len(), made.frames.len(), ids]
                    .into_iter()
                    .fold(size.frame_bytes, usize::saturating_add);
            }
        }
        size
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.packets.is_empty()
    }

    pub fn end_dispatch(&mut self, is_waiting: impl Fn(u64) -> bool) {
        let packets = &mut self.packets;
        self.passing.retain(|key| {
            let entry = packets.get_mut(key);
            let mut waits = false;
            for form in entry.into_iter().flat_map(|entry| &mut entry.forms) {
                let is_lone = form.is_lone_frame();
                if is_lone && is_waiting(form.lender) {
                    waits = true;
                } else if is_lone || form.is_failed() {
                    form.state = FormState::Unmade;
                }
            }
            waits
        });
        let checks = self
            .dispatched
            .len()
            .saturating_add(KEPT_CHECKS_PER_DISPATCH)
            .min(self.kept.len());
        for _ in 0..checks {
            let Some(key) = self.kept.pop_front() else {
                break;
            };
            if self.remove_over(key) {
                continue;
            }
            self.kept.push_back(key);
        }
        while let Some(key) = self.dispatched.pop() {
            let Some(entry) = self.packets.get_mut(&key) else {
                continue;
            };
            if !entry.kept && !entry.is_worth_keeping() {
                self.packets.remove(&key);
                continue;
            }
            for form in &mut entry.forms {
                form.recipients_in_dispatch = 0;
            }
            if mem::replace(&mut entry.kept, true) || self.remove_over(key) {
                continue;
            }
            self.kept.push_back(key);
        }
    }

    pub fn end_tick(&mut self) {
        self.turn = self.turn.wrapping_add(1);
    }

    fn remove_over(&mut self, key: PacketKey) -> bool {
        let turn = self.turn;
        let is_over = self
            .packets
            .get(&key)
            .is_none_or(|entry| entry.is_over(turn));
        if is_over {
            self.packets.remove(&key);
        }
        is_over
    }

    pub(crate) fn find(
        &self,
        packet: &Bytes,
        target: &FrameTarget<T::SharedForm>,
    ) -> Option<&FormState<T::Tally>> {
        let entry = self.packets.get(&PacketKey::of(packet))?;
        let mut forms = entry.forms.iter();
        let form = forms.find(|form| form.target == *target)?;
        Some(&form.state)
    }

    pub(crate) fn wanted(&self) -> impl Iterator<Item = WantedFrame<T::SharedForm>> {
        let entries = self
            .dispatched
            .iter()
            .filter_map(|key| self.packets.get(key));
        entries.flat_map(|entry| {
            let is_packed = matches!(entry.shape, SharedShape::Packed { .. });
            let unmade = entry.forms.iter().filter(move |form| {
                (form.recipients > 1 || is_packed)
                    && form.recipients_in_dispatch > 0
                    && matches!(form.state, FormState::Unmade)
            });
            unmade.map(|form| WantedFrame {
                source: entry.packet.clone(),
                shape: entry.shape,
                target: form.target.clone(),
                lender: form.lender,
            })
        })
    }

    fn form_mut(
        &mut self,
        key: PacketKey,
        target: &FrameTarget<T::SharedForm>,
    ) -> Option<&mut FormFrame<T>> {
        let entry = self.packets.get_mut(&key)?;
        entry.forms.iter_mut().find(|form| form.target == *target)
    }

    pub(crate) fn begin(&mut self, key: PacketKey, target: &FrameTarget<T::SharedForm>) {
        if let Some(form) = self.form_mut(key, target) {
            form.state = FormState::Making;
        }
    }

    pub(crate) fn end(
        &mut self,
        key: PacketKey,
        target: &FrameTarget<T::SharedForm>,
        end: FormEnd<T::Tally>,
    ) {
        let Some(form) = self.form_mut(key, target) else {
            return;
        };
        let packets = match &end {
            Ok(MadeForm::Frames(made)) => u64::from(made.count),
            Ok(MadeForm::Body(_)) => 1,
            Err(_) => 0,
        };
        form.state = FormState::Ended(end);
        let passes = form.is_lone_frame() || form.is_failed();
        let is_shared = form.recipients > 1;
        if passes {
            self.passing.push(key);
        }
        if is_shared {
            self.made = self.made.saturating_add(packets);
        }
    }

    pub fn end_task(&mut self, forms: &PlannedForms<T>, frames: Option<MadeFrames<T>>) {
        let mut ends = frames.into_iter().flat_map(|frames| frames.ends);
        for PlannedForm { key, target } in &forms.0 {
            let failed = Err(NoFrame::Failed(EndReason::Internal));
            self.end(*key, target, ends.next().unwrap_or(failed));
        }
    }

    pub fn take_made(&mut self) -> u64 {
        mem::take(&mut self.made)
    }
}

pub struct Recipients<T: FrameTransform = Identity> {
    forms: Vec<CountedForm<T::SharedForm>>,
    first_forms: FxHashMap<PacketKey, usize>,
    connection: u64,
    most_forms: usize,
}

pub(crate) struct CountedForm<Form> {
    pub(crate) packet: Bytes,
    pub(crate) shape: SharedShape,
    pub(crate) life: PacketLife,
    pub(crate) target: FrameTarget<Form>,
    pub(crate) count: usize,
    pub(crate) lender: u64,
    next: Option<usize>,
}

impl<T: FrameTransform> Default for Recipients<T> {
    fn default() -> Self {
        Self {
            forms: Vec::new(),
            first_forms: FxHashMap::default(),
            connection: 0,
            most_forms: 0,
        }
    }
}

impl<T: FrameTransform> Recipients<T> {
    pub fn visit(&mut self, connection: u64) {
        self.connection = connection;
    }

    pub(crate) fn add(
        &mut self,
        packet: &Bytes,
        shape: SharedShape,
        life: PacketLife,
        target: FrameTarget<T::SharedForm>,
    ) {
        let added = self.forms.len();
        let mut at = *self
            .first_forms
            .entry(PacketKey::of(packet))
            .or_insert(added);
        while let Some(form) = self.forms.get_mut(at) {
            if form.target == target {
                form.count = form.count.saturating_add(1);
                return;
            }
            at = *form.next.get_or_insert(added);
        }
        self.forms.push(CountedForm {
            packet: packet.clone(),
            shape,
            life,
            target,
            count: 1,
            lender: self.connection,
            next: None,
        });
    }

    pub(crate) fn drain(&mut self) -> impl Iterator<Item = CountedForm<T::SharedForm>> {
        self.most_forms = self.most_forms.max(self.forms.len());
        self.first_forms.clear();
        self.forms.drain(..)
    }

    pub fn release_spare(&mut self, kept: impl Fn(usize, usize) -> usize) {
        let used = mem::take(&mut self.most_forms);
        self.forms.shrink_to(kept(used, self.forms.capacity()));
        let places = self.first_forms.capacity();
        self.first_forms.shrink_to(kept(used, places));
    }
}

pub struct SharedBlocks<T: FrameTransform = Identity>(FxHashMap<PacketKey, RecordsOfForms<T>>);

struct RecordsOfForms<T: FrameTransform> {
    _source: Bytes,
    forms: Vec<(T::SharedForm, Option<SharedRecords<T::Tally>>)>,
}

#[derive(Clone)]
pub(crate) struct SharedRecords<Tally> {
    pub(crate) records: Bytes,
    pub(crate) change: Tally,
}

pub(crate) enum FoundRecords<Tally> {
    Shared(SharedRecords<Tally>),
    OfSession,
    Unknown,
}

impl<T: FrameTransform> Default for SharedBlocks<T> {
    fn default() -> Self {
        Self(FxHashMap::default())
    }
}

impl<T: FrameTransform> SharedBlocks<T> {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub(crate) fn find(&self, source: &Bytes, form: &T::SharedForm) -> FoundRecords<T::Tally> {
        let forms = self.0.get(&PacketKey::of(source));
        let found = forms.and_then(|held| held.forms.iter().find(|(held, _)| held == form));
        match found {
            Some((_, Some(shared))) => FoundRecords::Shared(shared.clone()),
            Some((_, None)) => FoundRecords::OfSession,
            None => FoundRecords::Unknown,
        }
    }

    pub(crate) fn hold(
        &mut self,
        source: Bytes,
        form: T::SharedForm,
        shared: Option<SharedRecords<T::Tally>>,
    ) {
        let held = self
            .0
            .entry(PacketKey::of(&source))
            .or_insert_with(|| RecordsOfForms {
                _source: source,
                forms: Vec::new(),
            });
        held.forms.push((form, shared));
    }
}

pub(crate) fn common_id<'a>(mut packets: impl Iterator<Item = &'a [u8]>) -> Option<i32> {
    let id = packet_id(packets.next()?).filter(|id| *id >= 0)?;
    packets
        .all(|packet| packet_id(packet) == Some(id))
        .then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMPRESSED: FrameTarget<()> = FrameTarget {
        form: (),
        compression: CompressionThreshold(256),
    };

    const PLAIN: FrameTarget<()> = FrameTarget {
        form: (),
        compression: CompressionThreshold(-1),
    };

    fn count(frames: &mut SharedFrames, packet: &Bytes, life: PacketLife, target: FrameTarget<()>) {
        let mut recipients = Recipients::default();
        recipients.add(packet, SharedShape::Packet, life, target);
        frames.count(&mut recipients);
    }

    fn make(frames: &mut SharedFrames, packet: &Bytes) {
        let made = MadeForm::Frames(FoundFrame {
            facts: Bytes::new(),
            frames: Bytes::new(),
            ids: FrameIds::Same(7),
            count: 1,
            change: (),
        });
        frames.end(PacketKey::of(packet), &COMPRESSED, Ok(made));
    }

    #[test]
    fn a_recipient_of_another_threshold_does_not_make_a_frame_shared() {
        let packet = Bytes::from(vec![7; 1000]);
        let mut frames = SharedFrames::<Identity>::default();
        for target in [PLAIN, COMPRESSED, COMPRESSED] {
            count(&mut frames, &packet, PacketLife::Dispatch, target);
        }
        let wanted: Vec<i32> = frames
            .wanted()
            .map(|wanted| wanted.target.compression.0)
            .collect();
        assert_eq!(wanted, [COMPRESSED.compression.0]);
    }

    #[test]
    fn slices_of_one_buffer_leave_the_cache_with_their_dispatch() {
        let buffer = Bytes::from(vec![7; 1000]);
        let mut frames = SharedFrames::<Identity>::default();
        for range in [0..500, 500..1000] {
            count(
                &mut frames,
                &buffer.slice(range),
                PacketLife::Dispatch,
                COMPRESSED,
            );
        }
        drop(buffer);
        frames.end_dispatch(|_| false);
        assert!(frames.is_empty());
    }

    #[test]
    fn a_held_entry_lives_as_long_as_another_owner_holds_its_packet() {
        let packet = Bytes::from(vec![7; 1000]);
        let mut frames = SharedFrames::<Identity>::default();
        count(&mut frames, &packet, PacketLife::Held, COMPRESSED);
        frames.end_dispatch(|_| false);
        count(&mut frames, &packet, PacketLife::Held, COMPRESSED);
        make(&mut frames, &packet);
        frames.end_dispatch(|_| false);
        assert!(matches!(
            frames.find(&packet, &COMPRESSED),
            Some(FormState::Ended(Ok(MadeForm::Frames(_))))
        ));

        drop(packet);
        frames.end_dispatch(|_| false);
        assert!(frames.packets.is_empty());
    }

    #[test]
    fn a_dispatch_entry_lives_while_its_sender_holds_and_repeats_the_packet() {
        #[derive(Debug)]
        enum End {
            SenderDrops,
            NoRecipient,
        }
        for end in [End::SenderDrops, End::NoRecipient] {
            let packet = Bytes::from(vec![7; 1000]);
            let mut frames = SharedFrames::<Identity>::default();
            for _ in 0..2 {
                count(&mut frames, &packet, PacketLife::Dispatch, COMPRESSED);
            }
            make(&mut frames, &packet);
            for _ in 0..3 {
                frames.end_dispatch(|_| false);
                count(&mut frames, &packet, PacketLife::Dispatch, COMPRESSED);
                assert_eq!(frames.wanted().count(), 0, "{end:?}");
            }
            let owned = match end {
                End::SenderDrops => {
                    drop(packet);
                    None
                }
                End::NoRecipient => Some(packet),
            };
            let ticks = owned.as_ref().map_or(1, |_| IDLE_TICKS + 2);
            for _ in 0..ticks {
                frames.end_dispatch(|_| false);
                frames.end_tick();
            }
            assert!(frames.is_empty(), "{end:?}");
        }
    }
}
