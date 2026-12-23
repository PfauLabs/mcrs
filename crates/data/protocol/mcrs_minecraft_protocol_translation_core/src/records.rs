use alloc::vec::Vec;

use mcrs_minecraft_protocol::bytes::BufMut;
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};

use crate::editor::Editor;
use crate::editor::Edits;
use crate::frame::Frame;
use crate::translate_error::Malformed;
use crate::translate_error::TranslateError;

const LENGTH: usize = 4;

pub struct Records<'a> {
    pub buf: &'a mut Vec<u8>,
    pub edits: &'a mut Edits,
}

impl Records<'_> {
    pub fn edit(
        &mut self,
        id: i32,
        body: &[u8],
        rule: impl FnOnce(&mut Editor<'_, '_>) -> Result<(), TranslateError>,
    ) -> Result<(), TranslateError> {
        let start = self.buf.len();
        let written = self.edited(start, id, body, rule);
        if written.is_err() {
            self.buf.truncate(start);
        }
        written
    }

    pub fn edit_changed(
        &mut self,
        id: i32,
        body: &[u8],
        rule: impl FnOnce(&mut Editor<'_, '_>) -> Result<(), TranslateError>,
    ) -> Result<bool, TranslateError> {
        let start = self.buf.len();
        let mut changed = false;
        self.edit(id, body, |e| {
            rule(e)?;
            changed = e.changed();
            Ok(())
        })?;
        if !changed {
            self.buf.truncate(start);
        }
        Ok(changed)
    }

    fn edited(
        &mut self,
        start: usize,
        id: i32,
        body: &[u8],
        rule: impl FnOnce(&mut Editor<'_, '_>) -> Result<(), TranslateError>,
    ) -> Result<(), TranslateError> {
        self.buf.extend_from_slice(&[0; LENGTH]);
        VarInt(id)
            .encode(&mut *self.buf)
            .map_err(|_| TranslateError::Internal)?;
        let mut editor = Editor::new(body, self.edits);
        rule(&mut editor)?;
        editor.finish(self.buf)?;
        self.seal(start)
    }

    pub fn rewrite(
        &mut self,
        start: usize,
        rebuilt: &mut Vec<u8>,
        rule: impl FnOnce(&[u8], &mut Vec<u8>) -> Result<(), TranslateError>,
    ) -> Result<(), TranslateError> {
        let rewritten = self.rewritten(start, rebuilt, rule);
        if rewritten.is_err() {
            self.buf.truncate(start);
        }
        rewritten
    }

    fn rewritten(
        &mut self,
        start: usize,
        rebuilt: &mut Vec<u8>,
        rule: impl FnOnce(&[u8], &mut Vec<u8>) -> Result<(), TranslateError>,
    ) -> Result<(), TranslateError> {
        let record = self.buf.get(start..).ok_or(TranslateError::Internal)?;
        let mut packet = record.get(LENGTH..).ok_or(TranslateError::Internal)?;
        let before = packet.len();
        VarInt::decode(&mut packet).map_err(|_| TranslateError::Internal)?;
        let header = LENGTH + before - packet.len();
        rebuilt.clear();
        rebuilt.extend_from_slice(packet);
        self.buf.truncate(start + header);
        rule(rebuilt, self.buf)?;
        self.seal(start)
    }

    pub fn copy(&mut self, id: i32, body: &[u8]) -> Result<(), TranslateError> {
        put_record(&mut *self.buf, id, body)
    }

    pub fn raw(&mut self, packet: &[u8]) -> Result<(), TranslateError> {
        put_raw(self.buf, packet)
    }

    fn seal(&mut self, start: usize) -> Result<(), TranslateError> {
        seal(self.buf.get_mut(start..).ok_or(TranslateError::Internal)?)
    }
}

pub(crate) fn seal(record: &mut [u8]) -> Result<(), TranslateError> {
    let (length, packet) = record
        .split_first_chunk_mut::<LENGTH>()
        .ok_or(TranslateError::Internal)?;
    let packet = u32::try_from(packet.len()).map_err(|_| TranslateError::Internal)?;
    *length = packet.to_be_bytes();
    Ok(())
}

pub fn put_raw(buf: &mut Vec<u8>, packet: &[u8]) -> Result<(), TranslateError> {
    let length = u32::try_from(packet.len()).map_err(|_| TranslateError::Internal)?;
    buf.extend_from_slice(&length.to_be_bytes());
    buf.extend_from_slice(packet);
    Ok(())
}

pub fn put_record(buf: &mut impl BufMut, id: i32, body: &[u8]) -> Result<(), TranslateError> {
    let length = VarInt(id)
        .written_size()
        .checked_add(body.len())
        .and_then(|length| u32::try_from(length).ok())
        .ok_or(TranslateError::Internal)?;
    buf.put_u32(length);
    VarInt(id)
        .encode(buf.writer())
        .map_err(|_| TranslateError::Internal)?;
    buf.put_slice(body);
    Ok(())
}

pub fn next_record<'a>(rest: &mut &'a [u8]) -> Result<Option<Frame<'a>>, TranslateError> {
    let Some(packet) = next_raw(rest)? else {
        return Ok(None);
    };
    let frame = split_id(packet).map_err(|_| TranslateError::Internal)?;
    Ok(Some(frame))
}

pub fn next_raw<'a>(rest: &mut &'a [u8]) -> Result<Option<&'a [u8]>, TranslateError> {
    if rest.is_empty() {
        return Ok(None);
    }
    let (length, tail) = rest
        .split_first_chunk::<LENGTH>()
        .ok_or(TranslateError::Internal)?;
    let length =
        usize::try_from(u32::from_be_bytes(*length)).map_err(|_| TranslateError::Internal)?;
    let (packet, tail) = tail
        .split_at_checked(length)
        .ok_or(TranslateError::Internal)?;
    *rest = tail;
    Ok(Some(packet))
}

pub fn split_id(packet: &[u8]) -> Result<Frame<'_>, TranslateError> {
    let mut body = packet;
    let id = VarInt::decode(&mut body)
        .map_err(|_| TranslateError::Malformed(Malformed::UnknownPacket(-1)))?;
    Ok(Frame { id: id.0, body })
}
