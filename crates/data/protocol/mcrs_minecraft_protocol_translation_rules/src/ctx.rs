use alloc::vec::Vec;

use mcrs_minecraft_protocol_translation_core::{
    Edits, HopContext, Records, SessionState, TranslateError,
};

use crate::stack::Stacks;

pub struct Ctx<'c, S> {
    pub hop: &'c HopContext,
    pub session: &'c mut SessionState,
    pub state: &'c mut S,
    pub out: Records<'c>,
    pub(crate) target: Result<i32, TranslateError>,
}

pub struct DownWalk<'a, 'c> {
    pub stacks: Stacks<'a>,
    pub edits: &'a mut Edits,
    pub scratch: &'a mut Vec<u8>,
    pub out: &'a mut Records<'c>,
}

impl<'c, S> Ctx<'c, S> {
    #[must_use]
    pub fn new(
        hop: &'c HopContext,
        session: &'c mut SessionState,
        state: &'c mut S,
        out: Records<'c>,
    ) -> Self {
        Self {
            hop,
            session,
            state,
            out,
            target: Err(TranslateError::Internal),
        }
    }

    pub fn target(&self) -> Result<i32, TranslateError> {
        self.target
    }

    pub fn down_walk(&mut self) -> DownWalk<'_, 'c> {
        let session = &mut *self.session;
        DownWalk {
            stacks: Stacks::new(
                &self.hop.down,
                &session.writer_facts.get().holder_ids,
                &mut session.counters.degraded,
            ),
            edits: &mut session.edits,
            scratch: &mut session.scratch,
            out: &mut self.out,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handled {
    Done,
    Pass,
}

impl Handled {
    #[must_use]
    pub fn edited(changed: bool) -> Self {
        if changed { Self::Done } else { Self::Pass }
    }
}
