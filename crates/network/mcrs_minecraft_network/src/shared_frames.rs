use std::collections::{HashMap, VecDeque};
use std::mem;

use bytes::Bytes;
use mcrs_minecraft_protocol::frame::{FrameError, FrameTransform, Identity, Translated};
use mcrs_minecraft_protocol::{CompressionThreshold, PacketEncoder};

use crate::outbound::packet_id;

const LONE_BYTES_PER_DISPATCH: usize = 512 * 1024;
const KEPT_CHECKS_PER_DISPATCH: usize = 64;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct SharedFrames<T: FrameTransform = Identity> {
    packets: HashMap<PacketKey, SharedPacket<T>>,
    dispatched: Vec<PacketKey>,
    kept: VecDeque<PacketKey>,
    encoder: PacketEncoder,
    lone_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharedAppend {
    Unframed,
    FrameMade,
    FrameReused,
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
    recipients: u32,
    recipients_in_dispatch: u32,
    kept: bool,
    frames: Vec<FormFrame<T>>,
}

struct FormFrame<T: FrameTransform> {
    form: T::SharedForm,
    compression: CompressionThreshold,
    found: FoundFrame<T::Tally>,
}

#[derive(Clone)]
pub(crate) struct FoundFrame<Tally> {
    pub(crate) frame: Bytes,
    pub(crate) id: i32,
    pub(crate) change: Tally,
}

pub(crate) struct SharedOutput<'a, T: FrameTransform> {
    pub(crate) form: T::SharedForm,
    pub(crate) compression: CompressionThreshold,
    pub(crate) packet: &'a [u8],
    pub(crate) translated: Translated,
    pub(crate) change: T::Tally,
}

impl<T: FrameTransform> Default for SharedFrames<T> {
    fn default() -> Self {
        Self {
            packets: HashMap::new(),
            dispatched: Vec::new(),
            kept: VecDeque::new(),
            encoder: PacketEncoder::default(),
            lone_bytes: 0,
        }
    }
}

impl<T: FrameTransform> SharedFrames<T> {
    pub fn add_recipient(&mut self, packet: &Bytes) {
        let key = PacketKey::of(packet);
        let entry = self.packets.entry(key).or_insert_with(|| SharedPacket {
            packet: packet.clone(),
            recipients: 0,
            recipients_in_dispatch: 0,
            kept: false,
            frames: Vec::new(),
        });
        if entry.recipients_in_dispatch == 0 {
            self.dispatched.push(key);
        }
        entry.recipients = entry.recipients.saturating_add(1);
        entry.recipients_in_dispatch = entry.recipients_in_dispatch.saturating_add(1);
    }

    pub fn end_dispatch(&mut self) {
        self.lone_bytes = 0;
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
            entry.recipients_in_dispatch = 0;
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
        form: &T::SharedForm,
        compression: CompressionThreshold,
    ) -> Option<FoundFrame<T::Tally>> {
        self.packets
            .get(&PacketKey::of(packet))?
            .frames
            .iter()
            .find(|made| made.compression == compression && made.form == *form)
            .map(|made| made.found.clone())
    }

    pub(crate) fn make(
        &mut self,
        packet: &Bytes,
        output: SharedOutput<'_, T>,
    ) -> Result<Option<FoundFrame<T::Tally>>, FrameError> {
        let Some(entry) = self.packets.get_mut(&PacketKey::of(packet)) else {
            return Ok(None);
        };
        if entry.recipients < 2 {
            return Ok(None);
        }
        let Some(id) = packet_id(output.packet).filter(|id| *id >= 0) else {
            return Ok(None);
        };
        let lone = output.translated == Translated::Written || entry.recipients_in_dispatch < 2;
        let lone_bytes = self.lone_bytes.saturating_add(packet.len());
        if lone && lone_bytes > LONE_BYTES_PER_DISPATCH {
            return Ok(None);
        }
        self.encoder
            .append_encoded(output.packet, output.compression)?;
        let found = FoundFrame {
            frame: Bytes::copy_from_slice(self.encoder.framed()),
            id,
            change: output.change,
        };
        self.encoder.clear();
        if lone {
            self.lone_bytes = lone_bytes;
        }
        entry.frames.push(FormFrame {
            form: output.form,
            compression: output.compression,
            found: found.clone(),
        });
        Ok(Some(found))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compressed(packet: &[u8]) -> SharedOutput<'_, Identity> {
        SharedOutput {
            form: (),
            compression: CompressionThreshold(256),
            packet,
            translated: Translated::Unchanged,
            change: (),
        }
    }

    #[test]
    fn an_entry_lives_as_long_as_another_owner_holds_its_packet() {
        let packet = Bytes::from(vec![7; 1000]);
        let mut frames = SharedFrames::<Identity>::default();
        frames.add_recipient(&packet);
        frames.end_dispatch();
        frames.add_recipient(&packet);
        assert!(frames.make(&packet, compressed(&packet)).unwrap().is_some());
        frames.end_dispatch();
        assert!(
            frames
                .find(&packet, &(), CompressionThreshold(256))
                .is_some()
        );

        drop(packet);
        frames.end_dispatch();
        assert!(frames.packets.is_empty());
    }
}
