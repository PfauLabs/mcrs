use alloc::vec::Vec;

use mcrs_minecraft_protocol::Encode;
use mcrs_minecraft_protocol::VarInt;

use crate::cursor::Cursor;
use crate::editor::Editor;
use crate::editor::Edits;
use crate::translate_error::{Malformed, TranslateError};

const LENGTH: usize = 4;

pub struct Records<'a> {
    pub buf: &'a mut Vec<u8>,
}

impl Records<'_> {
    pub fn packet(
        &mut self,
        id: i32,
        body: impl FnOnce(&mut Cursor<'_, '_>) -> Result<(), TranslateError>,
    ) -> Result<(), TranslateError> {
        let start = self.buf.len();
        self.buf.extend_from_slice(&[0; LENGTH]);
        let mut cursor = Cursor::new(&[], self.buf);
        let written = cursor
            .put_encoded(&VarInt(id))
            .and_then(|()| body(&mut cursor))
            .and_then(|()| self.seal(start));
        if written.is_err() {
            self.buf.truncate(start);
        }
        written
    }

    pub fn rewrite(
        &mut self,
        id: i32,
        body: &[u8],
        rule: impl FnOnce(&mut Cursor<'_, '_>) -> Result<(), TranslateError>,
    ) -> Result<(), TranslateError> {
        self.packet(id, |c| {
            let mut cursor = c.source(body);
            rule(&mut cursor)?;
            cursor.finish();
            Ok(())
        })
    }

    pub fn edit(
        &mut self,
        edits: &mut Edits,
        id: i32,
        body: &[u8],
        rule: impl FnOnce(&mut Editor<'_, '_>) -> Result<(), TranslateError>,
    ) -> Result<(), TranslateError> {
        let start = self.buf.len();
        let written = self.edited(start, edits, id, body, rule);
        if written.is_err() {
            self.buf.truncate(start);
        }
        written
    }

    fn edited(
        &mut self,
        start: usize,
        edits: &mut Edits,
        id: i32,
        body: &[u8],
        rule: impl FnOnce(&mut Editor<'_, '_>) -> Result<(), TranslateError>,
    ) -> Result<(), TranslateError> {
        self.buf.extend_from_slice(&[0; LENGTH]);
        VarInt(id)
            .encode(&mut *self.buf)
            .map_err(|_| TranslateError::Internal)?;
        let mut editor = Editor::new(body, edits);
        rule(&mut editor)?;
        editor.finish(self.buf)?;
        self.seal(start)
    }

    pub fn copy(&mut self, id: i32, body: &[u8]) -> Result<(), TranslateError> {
        self.packet(id, |c| c.put(body))
    }

    pub fn raw(&mut self, packet: &[u8]) -> Result<(), TranslateError> {
        let length = u32::try_from(packet.len()).map_err(|_| TranslateError::Internal)?;
        self.buf.extend_from_slice(&length.to_be_bytes());
        self.buf.extend_from_slice(packet);
        Ok(())
    }

    fn seal(&mut self, start: usize) -> Result<(), TranslateError> {
        let (length, packet) = self
            .buf
            .get_mut(start..)
            .and_then(|record| record.split_first_chunk_mut::<LENGTH>())
            .ok_or(TranslateError::Internal)?;
        let packet = u32::try_from(packet.len()).map_err(|_| TranslateError::Internal)?;
        *length = packet.to_be_bytes();
        Ok(())
    }
}

pub fn read_i32(input: &mut &[u8]) -> Result<i32, TranslateError> {
    let (bytes, rest) = input
        .split_first_chunk::<4>()
        .ok_or(TranslateError::Malformed(Malformed::Body))?;
    *input = rest;
    Ok(i32::from_be_bytes(*bytes))
}
