use std::collections::VecDeque;
use std::mem;

use bytes::Bytes;
use mcrs_minecraft_protocol::frame::{
    DeflatedBody, FrameError, FrameTransform, Identity, PacketLife, Translated,
};
use mcrs_minecraft_protocol::{CompressionThreshold, PacketEncoder, record_packets};
use rustc_hash::FxHashMap;

use crate::frame_output::packet_id;

const LONE_BYTES_PER_DISPATCH: usize = 512 * 1024;
const KEPT_CHECKS_PER_DISPATCH: usize = 64;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct SharedFrames<T: FrameTransform = Identity> {
    packets: FxHashMap<PacketKey, SharedPacket<T>>,
    dispatched: Vec<PacketKey>,
    kept: VecDeque<PacketKey>,
    encoder: PacketEncoder,
    lone: LoneBudget,
    records: FxHashMap<PacketKey, RecordsOfForms<T>>,
}

#[derive(Default)]
pub(crate) struct LoneBudget(usize);

impl LoneBudget {
    pub(crate) fn admits(
        &mut self,
        source: &Bytes,
        recipients: u32,
        translated: Translated,
    ) -> bool {
        let recipients = usize::try_from(recipients).unwrap_or(usize::MAX);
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharedAppend {
    Unframed,
    FrameMade,
    FrameReused,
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
struct PacketKey {
    address: usize,
    len: usize,
}

impl PacketKey {
    fn of(packet: &Bytes) -> Self {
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
    forms: Vec<FormFrame<T>>,
}

struct FormFrame<T: FrameTransform> {
    target: FrameTarget<T::SharedForm>,
    recipients: u32,
    recipients_in_dispatch: u32,
    prepared: Option<MadeFrame<T::Tally>>,
    made: Option<FoundFrame<T::Tally>>,
    body: Option<DeflatedBody>,
}

impl<T: FrameTransform> FormFrame<T> {
    fn found<Found: Clone>(&self, made: Option<&Found>) -> Option<SharedFrame<Found>> {
        match made {
            Some(found) => Some(SharedFrame::Made(found.clone())),
            None => (self.recipients > 1).then_some(SharedFrame::Wanted),
        }
    }
}

#[derive(Clone, PartialEq)]
pub(crate) struct FrameTarget<Form> {
    pub(crate) form: Form,
    pub(crate) compression: CompressionThreshold,
}

#[derive(Clone)]
pub(crate) struct FoundFrame<Tally> {
    pub(crate) frames: Bytes,
    pub(crate) id: i32,
    pub(crate) count: u32,
    pub(crate) change: Tally,
}

pub(crate) enum SharedFrame<Found> {
    Made(Found),
    Wanted,
}

pub(crate) struct MadeFrame<Tally> {
    pub(crate) found: FoundFrame<Tally>,
    pub(crate) translated: Translated,
}

pub(crate) struct WantedFrame<'a, Form> {
    pub(crate) source: &'a Bytes,
    pub(crate) shape: SharedShape,
    pub(crate) target: &'a FrameTarget<Form>,
    pub(crate) recipients: u32,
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
    pub(crate) translated: Translated,
    pub(crate) change: T::Tally,
}

impl<T: FrameTransform> Default for SharedFrames<T> {
    fn default() -> Self {
        Self {
            packets: FxHashMap::default(),
            dispatched: Vec::new(),
            kept: VecDeque::new(),
            encoder: PacketEncoder::default(),
            lone: LoneBudget::default(),
            records: FxHashMap::default(),
        }
    }
}

impl<T: FrameTransform> SharedFrames<T> {
    pub(crate) fn add_recipient(
        &mut self,
        packet: &Bytes,
        shape: SharedShape,
        life: PacketLife,
        target: FrameTarget<T::SharedForm>,
    ) {
        let key = PacketKey::of(packet);
        let entry = self.packets.entry(key).or_insert_with(|| SharedPacket {
            packet: packet.clone(),
            shape,
            life,
            kept: false,
            forms: Vec::new(),
        });
        if entry
            .forms
            .iter()
            .all(|form| form.recipients_in_dispatch == 0)
        {
            self.dispatched.push(key);
        }
        match entry.forms.iter_mut().find(|form| form.target == target) {
            Some(form) => {
                form.recipients = form.recipients.saturating_add(1);
                form.recipients_in_dispatch = form.recipients_in_dispatch.saturating_add(1);
            }
            None => entry.forms.push(FormFrame {
                target,
                recipients: 1,
                recipients_in_dispatch: 1,
                prepared: None,
                made: None,
                body: None,
            }),
        }
    }

    #[must_use]
    pub fn size(&self) -> SharedFramesSize {
        let mut size = SharedFramesSize::default();
        for entry in self.packets.values() {
            size.packets = size.packets.saturating_add(1);
            size.packet_bytes = size.packet_bytes.saturating_add(entry.packet.len());
            for made in entry.forms.iter().filter_map(|form| form.made.as_ref()) {
                size.frames = size.frames.saturating_add(1);
                size.frame_bytes = size.frame_bytes.saturating_add(made.frames.len());
            }
        }
        size
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.packets.is_empty() && self.records.is_empty()
    }

    pub(crate) fn find_records(
        &self,
        source: &Bytes,
        form: &T::SharedForm,
    ) -> FoundRecords<T::Tally> {
        let forms = self.records.get(&PacketKey::of(source));
        let found = forms.and_then(|held| held.forms.iter().find(|(held, _)| held == form));
        match found {
            Some((_, Some(shared))) => FoundRecords::Shared(shared.clone()),
            Some((_, None)) => FoundRecords::OfSession,
            None => FoundRecords::Unknown,
        }
    }

    pub(crate) fn hold_records(
        &mut self,
        source: Bytes,
        form: T::SharedForm,
        shared: Option<SharedRecords<T::Tally>>,
    ) {
        let held = self
            .records
            .entry(PacketKey::of(&source))
            .or_insert_with(|| RecordsOfForms {
                _source: source,
                forms: Vec::new(),
            });
        held.forms.push((form, shared));
    }

    pub fn end_dispatch(&mut self) {
        self.records.clear();
        self.lone = LoneBudget::default();
        let checks = self
            .dispatched
            .len()
            .saturating_add(KEPT_CHECKS_PER_DISPATCH)
            .min(self.kept.len());
        for _ in 0..checks {
            let Some(key) = self.kept.pop_front() else {
                break;
            };
            if self.remove_unowned(key) {
                continue;
            }
            self.kept.push_back(key);
        }
        while let Some(key) = self.dispatched.pop() {
            let Some(entry) = self.packets.get_mut(&key) else {
                continue;
            };
            if entry.life == PacketLife::Dispatch {
                self.packets.remove(&key);
                continue;
            }
            for form in &mut entry.forms {
                form.recipients_in_dispatch = 0;
                form.prepared = None;
            }
            if mem::replace(&mut entry.kept, true) || self.remove_unowned(key) {
                continue;
            }
            self.kept.push_back(key);
        }
    }

    fn remove_unowned(&mut self, key: PacketKey) -> bool {
        let unowned = self
            .packets
            .get(&key)
            .is_none_or(|entry| entry.packet.is_unique());
        if unowned {
            self.packets.remove(&key);
        }
        unowned
    }

    pub(crate) fn find(
        &self,
        packet: &Bytes,
        target: &FrameTarget<T::SharedForm>,
    ) -> Option<SharedFrame<FoundFrame<T::Tally>>> {
        let form = self.form(packet, target)?;
        form.found(form.made.as_ref())
    }

    pub(crate) fn find_body(
        &self,
        body: &Bytes,
        target: &FrameTarget<T::SharedForm>,
    ) -> Option<SharedFrame<DeflatedBody>> {
        let form = self.form(body, target)?;
        form.found(form.body.as_ref())
    }

    fn form(&self, packet: &Bytes, target: &FrameTarget<T::SharedForm>) -> Option<&FormFrame<T>> {
        self.packets
            .get(&PacketKey::of(packet))?
            .forms
            .iter()
            .find(|form| form.target == *target)
    }

    fn form_mut<'a>(
        packets: &'a mut FxHashMap<PacketKey, SharedPacket<T>>,
        packet: &Bytes,
        target: &FrameTarget<T::SharedForm>,
    ) -> Option<&'a mut FormFrame<T>> {
        packets
            .get_mut(&PacketKey::of(packet))?
            .forms
            .iter_mut()
            .find(|form| form.target == *target)
    }

    pub(crate) fn make_body(
        &mut self,
        body: &Bytes,
        target: &FrameTarget<T::SharedForm>,
    ) -> Result<Option<DeflatedBody>, FrameError> {
        let Some(form) = Self::form_mut(&mut self.packets, body, target) else {
            return Ok(None);
        };
        let found = self.encoder.deflate_body(body)?;
        form.body = Some(found.clone());
        Ok(Some(found))
    }

    pub(crate) fn make(
        &mut self,
        packet: &Bytes,
        target: &FrameTarget<T::SharedForm>,
        output: SharedOutput<'_, T>,
    ) -> Result<Option<FoundFrame<T::Tally>>, FrameError> {
        let Some(form) = Self::form_mut(&mut self.packets, packet, target) else {
            return Ok(None);
        };
        let Some(id) = common_id(output.packets.iter()) else {
            return Ok(None);
        };
        let recipients = form.recipients_in_dispatch;
        if !self.lone.admits(packet, recipients, output.translated) {
            return Ok(None);
        }
        let found = frame_output(&mut self.encoder, target.compression, id, &output)?;
        form.made = Some(found.clone());
        Ok(Some(found))
    }

    pub(crate) fn claim(
        &mut self,
        packet: &Bytes,
        target: &FrameTarget<T::SharedForm>,
    ) -> Option<FoundFrame<T::Tally>> {
        let form = Self::form_mut(&mut self.packets, packet, target)?;
        let MadeFrame { found, translated } = form.prepared.take()?;
        let recipients = form.recipients_in_dispatch;
        self.lone
            .admits(packet, recipients, translated)
            .then(|| form.made.insert(found).clone())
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
            })
        })
    }

    pub(crate) fn prepare(
        &mut self,
        packet: &Bytes,
        target: &FrameTarget<T::SharedForm>,
        made: MadeFrame<T::Tally>,
    ) {
        if let Some(form) = Self::form_mut(&mut self.packets, packet, target) {
            form.prepared = Some(made);
        }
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

    fn unchanged(packet: &[u8]) -> SharedOutput<'_, Identity> {
        SharedOutput {
            packets: Packets::One(packet),
            translated: Translated::Unchanged,
            change: (),
        }
    }

    #[test]
    fn a_recipient_of_another_threshold_does_not_make_a_frame_shared() {
        let packet = Bytes::from(vec![7; 1000]);
        let mut frames = SharedFrames::<Identity>::default();
        for target in [PLAIN, COMPRESSED, COMPRESSED] {
            frames.add_recipient(&packet, SharedShape::Packet, PacketLife::Dispatch, target);
        }
        let shared = [PLAIN, COMPRESSED].map(|target| frames.find(&packet, &target).is_some());
        assert_eq!(shared, [false, true]);
    }

    #[test]
    fn slices_of_one_buffer_leave_the_cache_with_their_dispatch() {
        let buffer = Bytes::from(vec![7; 1000]);
        let mut frames = SharedFrames::<Identity>::default();
        for range in [0..500, 500..1000] {
            frames.add_recipient(
                &buffer.slice(range),
                SharedShape::Packet,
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
        frames.add_recipient(&packet, SharedShape::Packet, PacketLife::Held, COMPRESSED);
        frames.end_dispatch();
        frames.add_recipient(&packet, SharedShape::Packet, PacketLife::Held, COMPRESSED);
        assert!(
            frames
                .make(&packet, &COMPRESSED, unchanged(&packet))
                .unwrap()
                .is_some()
        );
        frames.end_dispatch();
        assert!(matches!(
            frames.find(&packet, &COMPRESSED),
            Some(SharedFrame::Made(_))
        ));

        drop(packet);
        frames.end_dispatch();
        assert!(frames.packets.is_empty());
    }
}
