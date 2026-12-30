use alloc::vec::Vec;

use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::play_clientbound;
use mcrs_minecraft_protocol_translation_core::{Frame, Phase, TranslateError};

use mcrs_minecraft_protocol_translation_rules::{
    self as rules, ChunkPlan, ChunkScratch, Ctx, Hop, level_chunk,
};

pub fn translate_hop_down<S>(
    hop: &Hop<S>,
    ctx: &mut Ctx<'_, S>,
    phase: Phase,
    frame: Frame<'_>,
) -> Result<Translated, TranslateError> {
    let native = ctx.hop.plans.native_play().renumber(frame.id);
    if phase != Phase::Game || native != Ok(play_clientbound::LEVEL_CHUNK_WITH_LIGHT) {
        return rules::down(hop, ctx, phase, frame);
    }
    let plan = ChunkPlan::new(core::iter::once((hop.chunk, ctx.hop)));
    let plan = plan.ok_or(TranslateError::Internal)?;
    let (session, state) = (&*ctx.session, &mut *ctx.state);
    let quarts = hop.quarts.map(|walk| {
        move |at, input: &mut &[u8], out: &mut Vec<u8>| walk(session, state, at, input, out)
    });
    let scratch = ChunkScratch {
        sections: &mut *ctx.rebuilt,
        entries: &mut Vec::new(),
        biomes: &mut Vec::new(),
    };
    let lost = level_chunk(&plan, session, frame.body, scratch, &mut ctx.out, quarts)?;
    ctx.session.count_degraded(lost);
    Ok(Translated::Written)
}
