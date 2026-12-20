use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol_translation_775::HOP;
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Phase, Records, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{self as rules, Ctx};

pub fn down(
    hop: &HopContext,
    session: &mut SessionState,
    phase: Phase,
    frame: Frame<'_>,
    out: &mut Records<'_>,
) -> Result<Translated, TranslateError> {
    rules::down(
        &HOP,
        &mut Ctx {
            hop,
            session,
            state: &mut (),
            out: Records { buf: &mut *out.buf },
        },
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
        &mut Ctx {
            hop,
            session,
            state: &mut (),
            out: Records { buf: &mut *out.buf },
        },
        phase,
        frame,
    )
}
