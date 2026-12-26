use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol_translation_775::HOP;
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Phase, Records, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_fixtures::translate_hop_down;
use mcrs_minecraft_protocol_translation_rules::{self as rules, Ctx};

pub fn down(
    hop: &HopContext,
    session: &mut SessionState,
    phase: Phase,
    frame: Frame<'_>,
    out: &mut Records<'_>,
) -> Result<Translated, TranslateError> {
    translate_hop_down(
        &HOP,
        &mut Ctx::new(
            hop,
            session,
            &mut (),
            Records {
                buf: &mut *out.buf,
                edits: &mut *out.edits,
            },
            &mut Vec::new(),
        ),
        phase,
        frame,
    )
}

pub fn up(
    hop: &HopContext,
    session: &mut SessionState,
    phase: Phase,
    frame: Frame<'_>,
    out: &mut Records<'_>,
) -> Result<Translated, TranslateError> {
    rules::up(
        &HOP,
        &mut Ctx::new(
            hop,
            session,
            &mut (),
            Records {
                buf: &mut *out.buf,
                edits: &mut *out.edits,
            },
            &mut Vec::new(),
        ),
        phase,
        frame,
    )
}
