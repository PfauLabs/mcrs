use alloc::vec::Vec;

use mcrs_minecraft_protocol::bytes::BufMut;
use mcrs_minecraft_protocol::{
    Decode, Encode, RECORD_LENGTH_BYTES, VarInt, record_packets, write_raw_record,
};

use crate::editor::Editor;
use crate::editor::Edits;
use crate::frame::Frame;
use crate::translate_error::Malformed;
use crate::translate_error::TranslateError;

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
        let mut editor = Editor::new(body, self.edits);
        rule(&mut editor)?;
        put_edited(self.buf, id, editor)
    }

    pub fn edit_changed(
        &mut self,
        id: i32,
        body: &[u8],
        rule: impl FnOnce(&mut Editor<'_, '_>) -> Result<(), TranslateError>,
    ) -> Result<bool, TranslateError> {
        let mut editor = Editor::new(body, self.edits);
        rule(&mut editor)?;
        if !editor.changed() {
            editor.check_unchanged()?;
            return Ok(false);
        }
        put_edited(self.buf, id, editor)?;
        Ok(true)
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
        let mut packet = record
            .get(RECORD_LENGTH_BYTES..)
            .ok_or(TranslateError::Internal)?;
        let before = packet.len();
        VarInt::decode(&mut packet).map_err(|_| TranslateError::Internal)?;
        let header = RECORD_LENGTH_BYTES + before - packet.len();
        rebuilt.clear();
        rebuilt.extend_from_slice(packet);
        self.buf.truncate(start + header);
        rule(rebuilt, self.buf)?;
        self.seal(start)
    }

    pub fn write<R>(
        &mut self,
        id: i32,
        rule: impl FnOnce(&mut Vec<u8>) -> Result<R, TranslateError>,
    ) -> Result<R, TranslateError> {
        let start = self.buf.len();
        self.buf.extend_from_slice(&[0; RECORD_LENGTH_BYTES]);
        let written = VarInt(id)
            .encode(&mut *self.buf)
            .map_err(|_| TranslateError::Internal)
            .and_then(|()| rule(self.buf))
            .and_then(|value| self.seal(start).map(|()| value));
        if written.is_err() {
            self.buf.truncate(start);
        }
        written
    }

    pub fn copy(&mut self, id: i32, body: &[u8]) -> Result<(), TranslateError> {
        put_record(&mut *self.buf, id, body)
    }

    pub fn raw(&mut self, packet: &[u8]) -> Result<(), TranslateError> {
        put_raw(&mut *self.buf, packet)
    }

    fn seal(&mut self, start: usize) -> Result<(), TranslateError> {
        seal(self.buf.get_mut(start..).ok_or(TranslateError::Internal)?)
    }
}

fn put_edited(buf: &mut Vec<u8>, id: i32, editor: Editor<'_, '_>) -> Result<(), TranslateError> {
    let start = buf.len();
    let written = append_edited(buf, start, id, editor);
    if written.is_err() {
        buf.truncate(start);
    }
    written
}

fn append_edited(
    buf: &mut Vec<u8>,
    start: usize,
    id: i32,
    editor: Editor<'_, '_>,
) -> Result<(), TranslateError> {
    buf.extend_from_slice(&[0; RECORD_LENGTH_BYTES]);
    VarInt(id)
        .encode(&mut *buf)
        .map_err(|_| TranslateError::Internal)?;
    editor.finish(buf)?;
    seal(buf.get_mut(start..).ok_or(TranslateError::Internal)?)
}

pub(crate) fn seal(record: &mut [u8]) -> Result<(), TranslateError> {
    let (length, packet) = record
        .split_first_chunk_mut::<RECORD_LENGTH_BYTES>()
        .ok_or(TranslateError::Internal)?;
    let packet = u32::try_from(packet.len()).map_err(|_| TranslateError::Internal)?;
    *length = packet.to_be_bytes();
    Ok(())
}

pub fn put_raw(buf: &mut impl BufMut, packet: &[u8]) -> Result<(), TranslateError> {
    write_raw_record(buf, packet).map_err(|_| TranslateError::Internal)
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

pub fn record_frames(records: &[u8]) -> impl Iterator<Item = Result<Frame<'_>, TranslateError>> {
    record_packets(records).map(|packet| split_id(packet?).map_err(|_| TranslateError::Internal))
}

pub fn split_id(packet: &[u8]) -> Result<Frame<'_>, TranslateError> {
    let mut body = packet;
    let id = VarInt::decode(&mut body)
        .map_err(|_| TranslateError::Malformed(Malformed::UnknownPacket(-1)))?;
    Ok(Frame { id: id.0, body })
}
