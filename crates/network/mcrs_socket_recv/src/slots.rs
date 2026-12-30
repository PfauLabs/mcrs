use std::io;

use crate::{ReadHalf, Token};

pub(crate) struct Slots<S> {
    entries: Vec<Entry<S>>,
    free: Vec<u32>,
}

struct Entry<S> {
    turn: u32,
    used: Option<Slot<S>>,
}

pub(crate) struct Slot<S> {
    pub(crate) socket: ReadHalf,
    pub(crate) state: S,
}

impl<S> Slots<S> {
    pub(crate) fn new() -> Self {
        Self {
            entries: Vec::new(),
            free: Vec::new(),
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len() - self.free.len()
    }

    pub(crate) fn add(&mut self, socket: ReadHalf, state: S) -> io::Result<Token> {
        let used = Some(Slot { socket, state });
        if let Some(index) = self.free.pop()
            && let Some(entry) = self.entries.get_mut(index as usize)
        {
            entry.used = used;
            return Ok(Token {
                index,
                turn: entry.turn,
            });
        }
        let index = u32::try_from(self.entries.len())
            .ok()
            .filter(|index| *index < u32::MAX)
            .ok_or(io::ErrorKind::QuotaExceeded)?;
        self.entries.push(Entry { turn: 0, used });
        Ok(Token { index, turn: 0 })
    }

    fn entry(&mut self, token: Token) -> Option<&mut Entry<S>> {
        self.entries
            .get_mut(token.index())
            .filter(|entry| entry.turn == token.turn)
    }

    pub(crate) fn get_mut(&mut self, token: Token) -> Option<&mut Slot<S>> {
        self.entry(token)?.used.as_mut()
    }

    pub(crate) fn remove(&mut self, token: Token) -> Option<Slot<S>> {
        let entry = self.entry(token)?;
        let slot = entry.used.take()?;
        entry.turn = entry.turn.wrapping_add(1);
        self.free.push(token.index);
        Some(slot)
    }
}

impl From<Token> for u64 {
    fn from(token: Token) -> Self {
        Self::from(token.turn) << 32 | Self::from(token.index)
    }
}

impl From<u64> for Token {
    fn from(data: u64) -> Self {
        Self {
            index: data as u32,
            turn: (data >> 32) as u32,
        }
    }
}
