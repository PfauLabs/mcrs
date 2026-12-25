use std::collections::VecDeque;
use std::mem;

use bytes::Bytes;
use mcrs_minecraft_protocol::frame::{
    DeflatedBody, FrameError, FrameTransform, Identity, PacketLife, Translated,
};
use mcrs_minecraft_protocol::{CompressionThreshold, PacketEncoder, record_packets};
use rustc_hash::FxHashMap;

use crate::frame_output::packet_id;

const LENDERS: usize = 16;

const LONE_BYTES_PER_DISPATCH: usize = 512 * 1024;
const KEPT_CHECKS_PER_DISPATCH: usize = 64;
const IDLE_DISPATCHES: u32 = 1200;
const MIN_LONE_BYTES_KEPT: usize = 1024;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct SharedFrames<T: FrameTransform = Identity> {
    packets: FxHashMap<PacketKey, SharedPacket<T>>,
    dispatched: Vec<PacketKey>,
    kept: VecDeque<PacketKey>,
    turn: u32,
}

#[derive(Default)]
pub(crate) struct LoneBudget(usize);

impl LoneBudget {
    pub(crate) fn admits(
        &mut self,
        source: &Bytes,
        recipients: usize,
        translated: Translated,
    ) -> bool {
        if translated == Translated::Unchanged && recipients >= 2 {
            return true;
        }
        let bytes = self.0.saturating_add(source.len() / recipients.max(1));
        let admitted = bytes <= LONE_BYTES_PER_DISPATCH;
        if admitted {
            self.0 = bytes;
        }
        admitted
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharedAppend {
    Unframed,
    Framed,
    FrameFailed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SharedFramesSize {
    pub packets: usize,
    pub packet_bytes: usize,
    pub frames: usize,
    pub frame_bytes: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct PacketKey {
    address: usize,
    len: usize,
}

impl PacketKey {
    pub(crate) fn of(packet: &Bytes) -> Self {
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
        let is_idle = || turn.wrapping_sub(self.used) > IDLE_DISPATCHES;
        self.packet.is_unique() || (self.life == PacketLife::Dispatch && is_idle())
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
    made: Option<Result<MadeForm<T::Tally>, FrameError>>,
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
    pub(crate) frames: Bytes,
    pub(crate) id: i32,
    pub(crate) count: u32,
    pub(crate) change: Tally,
}

pub(crate) struct WantedFrame<'a, Form> {
    pub(crate) source: &'a Bytes,
    pub(crate) shape: SharedShape,
    pub(crate) target: &'a FrameTarget<Form>,
    pub(crate) recipients: usize,
    pub(crate) lender: u64,
}

#[derive(Clone, Copy)]
pub(crate) enum SharedShape {
    Packet,
    Run,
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
}

pub(crate) struct SharedOutput<'a, T: FrameTransform> {
    pub(crate) packets: Packets<'a>,
    pub(crate) change: T::Tally,
}

impl<T: FrameTransform> Default for SharedFrames<T> {
    fn default() -> Self {
        Self {
            packets: FxHashMap::default(),
            dispatched: Vec::new(),
            kept: VecDeque::new(),
            turn: 0,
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
                made: None,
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
                let Some(Ok(MadeForm::Frames(made))) = &form.made else {
                    continue;
                };
                size.frames = size.frames.saturating_add(1);
                size.frame_bytes = size.frame_bytes.saturating_add(made.frames.len());
            }
        }
        size
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.packets.is_empty()
    }

    pub fn end_dispatch(&mut self) {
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
                if matches!(form.made, Some(Err(_))) {
                    form.made = None;
                }
            }
            if mem::replace(&mut entry.kept, true) || self.remove_over(key) {
                continue;
            }
            self.kept.push_back(key);
        }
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
    ) -> Option<Result<&MadeForm<T::Tally>, FrameError>> {
        let entry = self.packets.get(&PacketKey::of(packet))?;
        let form = entry.forms.iter().find(|form| form.target == *target)?;
        let made = form.made.as_ref()?;
        Some(made.as_ref().map_err(|&error| error))
    }

    pub(crate) fn wanted(&self) -> impl Iterator<Item = WantedFrame<'_, T::SharedForm>> {
        let entries = self
            .dispatched
            .iter()
            .filter_map(|key| self.packets.get(key));
        entries.flat_map(|entry| {
            let unmade = entry.forms.iter().filter(|form| {
                form.recipients > 1 && form.recipients_in_dispatch > 0 && form.made.is_none()
            });
            unmade.map(|form| WantedFrame {
                source: &entry.packet,
                shape: entry.shape,
                target: &form.target,
                recipients: form.recipients_in_dispatch,
                lender: form.lender,
            })
        })
    }

    pub(crate) fn hold(
        &mut self,
        packet: &Bytes,
        target: &FrameTarget<T::SharedForm>,
        made: Result<MadeForm<T::Tally>, FrameError>,
    ) {
        let entry = self.packets.get_mut(&PacketKey::of(packet));
        let mut forms = entry.into_iter().flat_map(|entry| &mut entry.forms);
        if let Some(form) = forms.find(|form| form.target == *target) {
            form.made = Some(made);
        }
    }
}

pub struct Recipients<T: FrameTransform = Identity> {
    forms: Vec<CountedForm<T::SharedForm>>,
    first_forms: FxHashMap<PacketKey, usize>,
    connection: u64,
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
                if form.count <= at % LENDERS {
                    form.lender = self.connection;
                }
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
        self.first_forms.clear();
        self.forms.drain(..)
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

pub(crate) fn frame_output<T: FrameTransform>(
    encoder: &mut PacketEncoder,
    compression: CompressionThreshold,
    id: i32,
    output: &SharedOutput<'_, T>,
) -> Result<FoundFrame<T::Tally>, FrameError> {
    let mut count = 0u32;
    let encoded = output.packets.iter().try_for_each(|packet| {
        count = count.saturating_add(1);
        encoder.append_encoded(packet, compression)
    });
    let frames = Bytes::copy_from_slice(encoder.framed());
    encoder.clear();
    encoded?;
    Ok(FoundFrame {
        frames,
        id,
        count,
        change: output.change,
    })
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
        frames.end_dispatch();
        assert!(frames.is_empty());
    }

    #[test]
    fn a_held_entry_lives_as_long_as_another_owner_holds_its_packet() {
        let packet = Bytes::from(vec![7; 1000]);
        let mut frames = SharedFrames::<Identity>::default();
        count(&mut frames, &packet, PacketLife::Held, COMPRESSED);
        frames.end_dispatch();
        count(&mut frames, &packet, PacketLife::Held, COMPRESSED);
        let made = Ok(MadeForm::Frames(FoundFrame {
            frames: Bytes::new(),
            id: 7,
            count: 1,
            change: (),
        }));
        frames.hold(&packet, &COMPRESSED, made);
        frames.end_dispatch();
        assert!(matches!(
            frames.find(&packet, &COMPRESSED),
            Some(Ok(MadeForm::Frames(_)))
        ));

        drop(packet);
        frames.end_dispatch();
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
            let made = Ok(MadeForm::Frames(FoundFrame {
                frames: Bytes::new(),
                id: 7,
                count: 1,
                change: (),
            }));
            frames.hold(&packet, &COMPRESSED, made);
            for _ in 0..3 {
                frames.end_dispatch();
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
            let dispatches = owned.as_ref().map_or(1, |_| IDLE_DISPATCHES + 2);
            for _ in 0..dispatches {
                frames.end_dispatch();
            }
            assert!(frames.is_empty(), "{end:?}");
        }
    }
}
