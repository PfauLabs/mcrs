use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol_layout::Layouts;
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Phase, Plan, Records, SessionState, TranslateError, drop_unmapped,
};

use crate::item_packets::{item_packet, item_route};
use crate::stack::{StackRules, Stacks};
use crate::text::{Hovers, TextPacket};
use crate::walk::walk;

pub struct Ctx<'c, S> {
    pub hop: &'c HopContext,
    pub session: &'c mut SessionState,
    pub state: &'c mut S,
    pub out: Records<'c>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handled {
    Done,
    Pass,
}

pub type Hook<S> = fn(&mut Ctx<'_, S>, Frame<'_>) -> Result<Handled, TranslateError>;

pub struct HookRow<S: 'static> {
    pub phase: Phase,
    pub id: i32,
    pub hook: Hook<S>,
}

pub struct PhaseHook<S: 'static> {
    pub phase: Phase,
    pub hook: Hook<S>,
}

pub struct Hooks<S: 'static> {
    pub phases: &'static [PhaseHook<S>],
    pub packets: &'static [HookRow<S>],
}

#[derive(Clone, Copy)]
pub struct TextRow {
    pub phase: Phase,
    pub source: i32,
    pub target: i32,
    pub packet: TextPacket,
}

pub struct Hop<S: 'static> {
    pub protocol: i32,
    pub session: &'static [i32],
    pub layouts: Option<&'static Layouts>,
    pub texts: &'static [TextRow],
    pub hovers: &'static Hovers,
    pub stacks: &'static StackRules,
    pub down: Hooks<S>,
    pub up: Hooks<S>,
}

impl<S> HookRow<S> {
    #[must_use]
    pub const fn new(phase: Phase, id: i32, hook: Hook<S>) -> Self {
        Self { phase, id, hook }
    }

    #[must_use]
    pub const fn play(id: i32, hook: Hook<S>) -> Self {
        Self::new(Phase::Game, id, hook)
    }
}

impl TextRow {
    #[must_use]
    pub const fn new(phase: Phase, source: i32, target: i32, packet: TextPacket) -> Self {
        Self {
            phase,
            source,
            target,
            packet,
        }
    }

    #[must_use]
    pub const fn play(source: i32, target: i32, packet: TextPacket) -> Self {
        Self::new(Phase::Game, source, target, packet)
    }

    #[must_use]
    pub const fn configuration(source: i32, target: i32, packet: TextPacket) -> Self {
        Self::new(Phase::Configuration, source, target, packet)
    }
}

impl<S> Hooks<S> {
    #[must_use]
    pub const fn unique(&self) -> bool {
        let mut rest = self.packets;
        while let [row, tail @ ..] = rest {
            if hooked(tail, row.phase, row.id) {
                return false;
            }
            rest = tail;
        }
        let mut rest = self.phases;
        while let [row, tail @ ..] = rest {
            let mut others = tail;
            while let [other, more @ ..] = others {
                if same(other.phase, row.phase) {
                    return false;
                }
                others = more;
            }
            rest = tail;
        }
        true
    }

    fn run(
        &self,
        ctx: &mut Ctx<'_, S>,
        phase: Phase,
        frame: Frame<'_>,
    ) -> Result<Handled, TranslateError> {
        if let Some(row) = self.phases.iter().find(|row| row.phase == phase)
            && (row.hook)(ctx, frame)? == Handled::Done
        {
            return Ok(Handled::Done);
        }
        match self
            .packets
            .iter()
            .find(|row| row.phase == phase && row.id == frame.id)
        {
            Some(row) => (row.hook)(ctx, frame),
            None => Ok(Handled::Pass),
        }
    }
}

impl<S> Hop<S> {
    #[must_use]
    pub fn is_session(&self, phase: Phase, id: i32) -> bool {
        phase == Phase::Game && self.session.contains(&id)
    }

    #[must_use]
    pub const fn unique(&self) -> bool {
        if !self.down.unique() || !self.up.unique() {
            return false;
        }
        let mut rest = self.texts;
        while let [row, tail @ ..] = rest {
            if hooked(self.down.packets, row.phase, row.source) {
                return false;
            }
            let mut others = tail;
            while let [other, more @ ..] = others {
                if same(other.phase, row.phase) && other.source == row.source {
                    return false;
                }
                others = more;
            }
            rest = tail;
        }
        true
    }
}

const fn same(left: Phase, right: Phase) -> bool {
    left as u8 == right as u8
}

const fn hooked<S>(rows: &[HookRow<S>], phase: Phase, id: i32) -> bool {
    let mut rest = rows;
    while let [row, tail @ ..] = rest {
        if same(row.phase, phase) && row.id == id {
            return true;
        }
        rest = tail;
    }
    false
}

pub fn down<S>(
    hop: &Hop<S>,
    ctx: &mut Ctx<'_, S>,
    phase: Phase,
    frame: Frame<'_>,
) -> Result<Translated, TranslateError> {
    let start = ctx.out.buf.len();
    if hop.down.run(ctx, phase, frame)? == Handled::Done
        || items(hop, ctx, phase, frame)? == Handled::Done
        || leaves(hop, ctx, phase, frame)? == Handled::Done
        || text(hop, ctx, phase, frame)? == Handled::Done
    {
        return Ok(Translated::Written);
    }
    let plan = ctx.hop.plans.down(phase);
    finish(ctx, plan, start, frame)
}

pub fn up<S>(
    hop: &Hop<S>,
    ctx: &mut Ctx<'_, S>,
    phase: Phase,
    frame: Frame<'_>,
) -> Result<Translated, TranslateError> {
    let start = ctx.out.buf.len();
    if hop.up.run(ctx, phase, frame)? == Handled::Done {
        return Ok(Translated::Written);
    }
    let plan = ctx.hop.plans.up(phase);
    finish(ctx, plan, start, frame)
}

pub fn dropped<S>(ctx: &mut Ctx<'_, S>, _: Frame<'_>) -> Result<Handled, TranslateError> {
    ctx.session.count_drop();
    Ok(Handled::Done)
}

fn items<S>(
    hop: &Hop<S>,
    ctx: &mut Ctx<'_, S>,
    phase: Phase,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    if phase != Phase::Game {
        return Ok(Handled::Pass);
    }
    let Some(route) = item_route(&ctx.hop.plans, frame.id)? else {
        return Ok(Handled::Pass);
    };
    let session = &mut *ctx.session;
    let mut stacks = Stacks::new(
        &ctx.hop.down,
        &session.writer_facts.get().holder_ids,
        &mut session.counters.degraded,
    );
    let (edits, scratch) = (&mut session.edits, &mut session.scratch);
    item_packet(
        hop.stacks,
        route,
        &mut stacks,
        edits,
        scratch,
        frame.body,
        &mut ctx.out,
    )?;
    Ok(Handled::Done)
}

fn leaves<S>(
    hop: &Hop<S>,
    ctx: &mut Ctx<'_, S>,
    phase: Phase,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let Some(layouts) = hop.layouts else {
        return Ok(Handled::Pass);
    };
    let table = match phase {
        Phase::Login => "login/clientbound",
        Phase::Configuration => "configuration/clientbound",
        Phase::Game => "play/clientbound",
    };
    let Some(packet) = layouts
        .packet(table, frame.id)
        .filter(|packet| packet.edited)
    else {
        return Ok(Handled::Pass);
    };
    let plan = ctx.hop.plans.down(phase);
    let Ok(target) = plan.map_or(Ok(frame.id), |plan| plan.renumber(frame.id)) else {
        return Ok(Handled::Pass);
    };
    let session = &mut *ctx.session;
    let stacks = Stacks::new(
        &ctx.hop.down,
        &session.writer_facts.get().holder_ids,
        &mut session.counters.degraded,
    );
    let start = ctx.out.buf.len();
    let mut degraded = None;
    ctx.out.edit(&mut session.edits, target, frame.body, |e| {
        let count = walk(layouts, &packet.layout, hop.hovers, hop.stacks, stacks, e)?;
        if e.changed() {
            degraded = Some(count);
        }
        Ok(())
    })?;
    let Some(degraded) = degraded else {
        ctx.out.buf.truncate(start);
        return Ok(Handled::Pass);
    };
    ctx.session.count_degraded(degraded);
    Ok(Handled::Done)
}

fn text<S>(
    hop: &Hop<S>,
    ctx: &mut Ctx<'_, S>,
    phase: Phase,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let Some(row) = hop
        .texts
        .iter()
        .find(|row| row.phase == phase && row.source == frame.id)
    else {
        return Ok(Handled::Pass);
    };
    let edits = &mut ctx.session.edits;
    let Some(degraded) =
        hop.hovers
            .rewrite(&mut ctx.out, edits, row.target, row.packet, frame.body)?
    else {
        return Ok(Handled::Pass);
    };
    ctx.session.count_degraded(degraded);
    Ok(Handled::Done)
}

fn finish<S>(
    ctx: &mut Ctx<'_, S>,
    plan: Option<Plan>,
    start: usize,
    frame: Frame<'_>,
) -> Result<Translated, TranslateError> {
    if ctx.out.buf.len() == start {
        return Ok(drop_unmapped(ctx.session, plan, frame.id));
    }
    let target = plan.map_or(Ok(frame.id), |plan| plan.renumber(frame.id))?;
    ctx.out.copy(target, frame.body)?;
    Ok(Translated::Written)
}
