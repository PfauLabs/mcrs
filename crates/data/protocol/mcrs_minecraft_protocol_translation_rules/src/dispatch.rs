use alloc::vec::Vec;
use mcrs_minecraft_protocol_layout::{Layout, PacketLayout};

use mcrs_minecraft_chunk::POSITION_BYTES;
use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::PacketSide;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::configuration::ServerboundSelectKnownPacks;
use mcrs_minecraft_protocol::frame::{Subjects, Translated};
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::wire::decode_whole;
use mcrs_minecraft_protocol_clientbound::packet_ids::v778::play_clientbound;
use mcrs_minecraft_protocol_translation_core::HolderIds;
use mcrs_minecraft_protocol_translation_core::Part;
use mcrs_minecraft_protocol_translation_core::{
    Direction, DownScope, Editor, Frame, HopContext, MALFORMED, Phase, Plan, Records, SessionState,
    TranslateError, drop_unmapped, renumber,
};

use crate::chunk::{
    ChunkPlan, ChunkRules, ChunkScratch, LevelEvents, QuartWalk, block_entity_counted,
    block_entity_nbt, block_entity_types, level_chunk, map_section_updates,
};
use crate::command_tree::{NodeChecks, argument_parser, command_nodes, suggestion_name};
use crate::entity::EntityDataRules;
use crate::item_packets::{
    ClientStack, CreativeSlot, HiddenWindows, WindowEnd, advancements, clears_creative_slot,
    creative_slot, item_packet, item_route,
};
use crate::particles::{map_sound, sound_key_field, sound_source_field};
use crate::stack::{StackRules, Stacks};
use crate::text::{Hovers, KeySubstitute, same_key};
use crate::walk::walk;

const STOPS_SOURCE: u8 = 1;
const STOPS_SOUND: u8 = 2;
const ITEM: &str = "minecraft:item";

pub struct Ctx<'c, S> {
    pub hop: &'c HopContext,
    pub session: &'c mut SessionState,
    pub state: &'c mut S,
    pub out: Records<'c>,
    pub rebuilt: &'c mut Vec<u8>,
    target: Result<i32, TranslateError>,
}

pub(crate) struct DownWalk<'a, 'c> {
    pub stacks: Stacks<'a>,
    pub rebuilt: &'a mut Vec<u8>,
    pub out: &'a mut Records<'c>,
}

impl<'c, S> Ctx<'c, S> {
    #[must_use]
    pub fn new(
        hop: &'c HopContext,
        session: &'c mut SessionState,
        state: &'c mut S,
        out: Records<'c>,
        rebuilt: &'c mut Vec<u8>,
    ) -> Self {
        rebuilt.clear();
        Self {
            hop,
            session,
            state,
            out,
            rebuilt,
            target: Err(TranslateError::Internal),
        }
    }

    pub fn target(&self) -> Result<i32, TranslateError> {
        self.target
    }

    pub(crate) fn down_walk(&mut self) -> DownWalk<'_, 'c> {
        let session = &mut *self.session;
        DownWalk {
            stacks: Stacks::new(
                &self.hop.down,
                &session.registries.writer.get().holder_ids,
                &mut session.counters.degraded,
            ),
            rebuilt: &mut *self.rebuilt,
            out: &mut self.out,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handled {
    Done,
    Unchanged,
    Pass,
}

impl Handled {
    #[must_use]
    pub fn edited(changed: bool) -> Self {
        if changed { Self::Done } else { Self::Unchanged }
    }
}

pub fn hidden_window(
    windows: &mut HiddenWindows,
    session: &mut SessionState,
    body: &[u8],
    end: WindowEnd,
) -> Result<Handled, TranslateError> {
    if !windows.swallows(body, end)? {
        return Ok(Handled::Pass);
    }
    session.count_drop();
    Ok(Handled::Done)
}

pub fn commands<S>(c: &mut Ctx<'_, S>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    command_tree(
        c,
        frame,
        NodeChecks::Lenient,
        argument_parser,
        suggestion_name,
    )
}

pub fn command_tree<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    checks: NodeChecks,
    parser: fn(&HopContext, &SessionState, &mut Editor<'_, '_>) -> Result<(), TranslateError>,
    suggestions: fn(&mut Editor<'_, '_>) -> Result<(), TranslateError>,
) -> Result<Handled, TranslateError> {
    command_tree_with(c, frame, checks, parser, suggestions, |_, _, _| Ok(()))
}

pub type NodeFinish =
    for<'a> fn(&mut Editor<'a, '_>, &Part<'a, u8>, Option<&'a [u8]>) -> Result<(), TranslateError>;

pub fn command_tree_with<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    checks: NodeChecks,
    parser: fn(&HopContext, &SessionState, &mut Editor<'_, '_>) -> Result<(), TranslateError>,
    suggestions: fn(&mut Editor<'_, '_>) -> Result<(), TranslateError>,
    finish: NodeFinish,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let hop = c.hop;
    let state = &*c.session;
    let written = c.out.edit_changed(target, frame.body, |e| {
        command_nodes(e, checks, |e| parser(hop, state, e), suggestions, finish)
    });
    written.map(Handled::edited)
}

pub fn section_blocks_update<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let states = &c.hop.down.block_state;
    c.out
        .edit_changed(target, frame.body, |e| map_section_updates(e, states))
        .map(Handled::edited)
}

pub fn level_event<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    events: LevelEvents<'_>,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let mut input = frame.body;
    let event = i32::decode(&mut input).map_err(|_| MALFORMED)?;
    if events.dropped.contains(&event) {
        c.session.count_drop();
        return Ok(Handled::Done);
    }
    let states = &c.hop.down.block_state;
    c.out
        .edit_changed(target, frame.body, |e| events.edit(e, states))
        .map(Handled::edited)
}

pub fn level_particles<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    particle: impl FnOnce(&mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let DownWalk {
        mut stacks, out, ..
    } = c.down_walk();
    let head = stacks
        .remaps()
        .from
        .level_particles_head
        .ok_or(TranslateError::Internal)?;
    out.edit_changed(target, frame.body, |e| {
        e.bytes(head)?;
        particle(&mut stacks, e)?;
        if !e.rest().is_empty() {
            return Err(MALFORMED);
        }
        Ok(())
    })
    .map(Handled::edited)
}

pub fn explode<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    explosion: impl FnOnce(&mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let DownWalk {
        mut stacks, out, ..
    } = c.down_walk();
    out.edit_changed(target, frame.body, |e| explosion(&mut stacks, e))
        .map(Handled::edited)
}

pub fn creative_slot_packet<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    rules: &StackRules,
) -> Result<Handled, TranslateError> {
    creative_stack(c, frame, rules, ClientStack::WithLengths)
}

pub fn bare_creative_slot_packet<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    rules: &StackRules,
) -> Result<Handled, TranslateError> {
    creative_stack(c, frame, rules, ClientStack::Bare)
}

fn creative_stack<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    rules: &StackRules,
    form: ClientStack,
) -> Result<Handled, TranslateError> {
    if clears_creative_slot(frame.body)? {
        return Ok(Handled::Unchanged);
    }
    let target = c.target()?;
    let session = &mut *c.session;
    let mut stacks = Stacks::new(&c.hop.up, HolderIds::empty(), &mut session.counters.pruned)
        .with_registry_keys(session.registries.keys.get());
    creative_slot(
        rules,
        &mut stacks,
        c.rebuilt,
        &CreativeSlot {
            packet: target,
            form,
            body: frame.body,
        },
        &mut c.out,
    )
    .map(|()| Handled::Done)
}

pub fn advancements_packet<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    rules: &StackRules,
    tail: impl FnOnce(&mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let DownWalk {
        mut stacks, out, ..
    } = c.down_walk();
    out.edit_changed(target, frame.body, |e| {
        advancements(rules, &mut stacks, e)?;
        tail(&mut stacks, e)
    })
    .map(Handled::edited)
}

pub fn sound<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    table: &[KeySubstitute],
    source: impl Fn(i32) -> i32,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let DownWalk {
        mut stacks, out, ..
    } = c.down_walk();
    out.edit_changed(target, frame.body, |e| {
        map_sound(&mut stacks, table, e)?;
        sound_source_field(e, source)
    })
    .map(Handled::edited)
}

pub fn stop_sound<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    table: &[KeySubstitute],
    source: impl Fn(i32) -> i32,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    c.out
        .edit_changed(target, frame.body, |e| {
            let flags = *e.read::<u8>()?.value();
            if flags & STOPS_SOURCE != 0 {
                sound_source_field(e, source)?;
            }
            if flags & STOPS_SOUND != 0 {
                sound_key_field(table, e)?;
            }
            Ok(())
        })
        .map(Handled::edited)
}

pub fn item_cooldown<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    table: &[KeySubstitute],
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let mut input = frame.body;
    let group = <&str>::decode(&mut input).map_err(|_| MALFORMED)?;
    let Some(row) = table
        .iter()
        .find(|row| row.registry == ITEM && same_key(row.key, group))
    else {
        return Ok(Handled::Pass);
    };
    c.out.edit(target, frame.body, |e| {
        let field = e.read::<&str>()?;
        e.replace(&field, &row.substitute)?;
        e.read::<VarInt>().map(drop)
    })?;
    Ok(Handled::Done)
}

pub fn block_entity_data(
    hop: &HopContext,
    session: &mut SessionState,
    target: i32,
    keys: fn(&mut NbtTag) -> u64,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<Handled, TranslateError> {
    let types = block_entity_types(hop)?;
    let mut input = body.get(POSITION_BYTES..).ok_or(MALFORMED)?;
    let kind = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let kind = u32::try_from(kind).map_err(|_| MALFORMED)?;
    if types.get(kind).is_none() {
        session.count_drop();
        return Ok(Handled::Done);
    }
    let degraded = &mut session.counters.degraded;
    out.edit_changed(target, body, |e| {
        e.bytes(POSITION_BYTES)?;
        e.map_var_int(&types)?;
        *degraded = degraded.saturating_add(block_entity_nbt(e, keys)?);
        Ok(())
    })
    .map(Handled::edited)
}

pub fn block_entity_data_counted<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    keys: fn(&mut NbtTag) -> u64,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let session = &mut *c.session;
    let degraded = &mut session.counters.degraded;
    c.out
        .edit_changed(target, frame.body, |e| {
            e.bytes(POSITION_BYTES)?;
            e.read::<VarInt>()?;
            block_entity_counted(e, degraded, keys)
        })
        .map(Handled::edited)
}

const MAX_KNOWN_PACKS: usize = 64;

pub fn no_known_packs<S>(c: &mut Ctx<'_, S>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let (session, out) = (&mut *c.session, &mut c.out);
    let answer: ServerboundSelectKnownPacks = decode_whole(frame.body)?;
    if answer.known_packs.len() > MAX_KNOWN_PACKS {
        return Err(MALFORMED);
    }
    out.edit(target, &[], |e| {
        let here = e.here();
        e.insert(&here, &VarInt(0))
    })?;
    session.count_pruned(u64::try_from(answer.known_packs.len()).unwrap_or(u64::MAX));
    Ok(Handled::Done)
}

pub(crate) type Hook<S> = fn(&mut Ctx<'_, S>, Frame<'_>) -> Result<Handled, TranslateError>;

pub struct HookRow<S: 'static> {
    pub phase: Phase,
    pub id: i32,
    pub hook: Hook<S>,
    pub reads: HookReads,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookReads {
    Session,
    EntityType,
    PacketOnly { adds: &'static [i32] },
}

pub struct PhaseHook<S: 'static> {
    pub phase: Phase,
    pub hook: Hook<S>,
}

pub struct Hooks<S: 'static> {
    pub phases: &'static [PhaseHook<S>],
    pub packets: &'static [HookRow<S>],
}

pub struct Hop<S: 'static> {
    pub protocol: i32,
    pub session: &'static [i32],
    pub entities: &'static [i32],
    pub hovers: &'static Hovers,
    pub stacks: &'static StackRules,
    pub chunk: ChunkRules,
    pub quarts: Option<QuartWalk<S>>,
    pub entity_data: EntityDataRules<S>,
    pub down: Hooks<S>,
    pub up: Hooks<S>,
}

impl<S> HookRow<S> {
    #[must_use]
    pub const fn new(phase: Phase, id: i32, hook: Hook<S>) -> Self {
        Self {
            phase,
            id,
            hook,
            reads: HookReads::Session,
        }
    }

    #[must_use]
    pub const fn play_packet_only(id: i32, adds: &'static [i32], hook: Hook<S>) -> Self {
        Self {
            phase: Phase::Game,
            id,
            hook,
            reads: HookReads::PacketOnly { adds },
        }
    }

    #[must_use]
    pub const fn play_entity_type(id: i32, hook: Hook<S>) -> Self {
        Self {
            phase: Phase::Game,
            id,
            hook,
            reads: HookReads::EntityType,
        }
    }

    #[must_use]
    pub const fn play(id: i32, hook: Hook<S>) -> Self {
        Self::new(Phase::Game, id, hook)
    }
}

impl<S> Hooks<S> {
    #[must_use]
    pub(crate) const fn unique(&self) -> bool {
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

    fn hooked(&self, phase: Phase, id: i32) -> bool {
        self.phases.iter().any(|row| row.phase == phase) || hooked(self.packets, phase, id)
    }

    fn run(
        &self,
        ctx: &mut Ctx<'_, S>,
        phase: Phase,
        plan: Option<Plan>,
        frame: Frame<'_>,
    ) -> Result<Handled, TranslateError> {
        if let Some(row) = self.phases.iter().find(|row| row.phase == phase) {
            ctx.target = renumber(plan, frame.id);
            let handled = (row.hook)(ctx, frame)?;
            if handled != Handled::Pass {
                return Ok(handled);
            }
        }
        match self
            .packets
            .iter()
            .find(|row| row.phase == phase && row.id == frame.id)
        {
            Some(row) => {
                ctx.target = renumber(plan, frame.id);
                (row.hook)(ctx, frame)
            }
            None => Ok(Handled::Pass),
        }
    }
}

impl<S> Hop<S> {
    #[must_use]
    pub fn is_session(&self, phase: Phase, id: i32, subjects: Subjects) -> bool {
        let is_entity = subjects == Subjects::Any && self.entities.contains(&id);
        phase == Phase::Game && (is_entity || self.session.contains(&id))
    }

    #[must_use]
    pub fn stops(&self, hop: &HopContext, direction: Direction, phase: Phase, id: i32) -> bool {
        match direction {
            Direction::Down => {
                self.is_session(phase, id, Subjects::Any)
                    || self.down.hooked(phase, id)
                    || (phase == Phase::Game && is_level_chunk(hop, id))
                    || (phase == Phase::Game && !matches!(item_route(&hop.plans, id), Ok(None)))
                    || edited_layout(hop, phase, id).is_some()
            }
            Direction::Up => self.up.hooked(phase, id),
        }
    }

    pub fn play_scope(
        &self,
        hop: &HopContext,
        id: i32,
        subjects: Subjects,
        written: &mut Vec<i32>,
    ) -> DownScope {
        if self.is_session(Phase::Game, id, subjects) {
            return DownScope::Writer;
        }
        let is_play = |phase| phase == Phase::Game;
        if is_level_chunk(hop, id) || self.down.phases.iter().any(|row| is_play(row.phase)) {
            return DownScope::Queue;
        }
        let target = hop.plans.play_down().renumber(id).ok();
        written.extend(target);
        let is_entity = self.entities.contains(&id);
        if is_entity && subjects == Subjects::Players {
            return DownScope::Version;
        }
        let mut rows = self.down.packets.iter();
        let row = rows.find(|row| is_play(row.phase) && row.id == id);
        match row.map(|row| row.reads) {
            Some(HookReads::PacketOnly { adds }) => {
                written.extend_from_slice(adds);
                DownScope::Version
            }
            Some(HookReads::EntityType) if is_entity => DownScope::Version,
            None if is_entity || target.is_some() => DownScope::Version,
            _ => DownScope::Queue,
        }
    }

    #[must_use]
    pub const fn unique(&self) -> bool {
        self.down.unique() && self.up.unique()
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
    let plan = ctx.hop.plans.down(phase);
    let mut handled = hop.down.run(ctx, phase, plan, frame)?;
    if handled == Handled::Pass && phase == Phase::Game && is_level_chunk(ctx.hop, frame.id) {
        handled = chunk(hop, ctx, frame)?;
    }
    if handled == Handled::Pass {
        handled = items(hop, ctx, phase, frame)?;
    }
    if handled == Handled::Pass {
        handled = leaves(hop, ctx, phase, frame)?;
    }
    if handled == Handled::Done {
        return Ok(Translated::Written);
    }
    finish(ctx, plan, start, frame)
}

pub fn up<S>(
    hop: &Hop<S>,
    ctx: &mut Ctx<'_, S>,
    phase: Phase,
    frame: Frame<'_>,
) -> Result<Translated, TranslateError> {
    let start = ctx.out.buf.len();
    let plan = ctx.hop.plans.up(phase);
    if hop.up.run(ctx, phase, plan, frame)? == Handled::Done {
        return Ok(Translated::Written);
    }
    finish(ctx, plan, start, frame)
}

pub fn dropped<S>(ctx: &mut Ctx<'_, S>, _: Frame<'_>) -> Result<Handled, TranslateError> {
    ctx.session.count_drop();
    Ok(Handled::Done)
}

fn is_level_chunk(hop: &HopContext, id: i32) -> bool {
    hop.plans.native_play().renumber(id) == Ok(play_clientbound::LEVEL_CHUNK_WITH_LIGHT)
}

fn chunk<S>(
    hop: &Hop<S>,
    ctx: &mut Ctx<'_, S>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let route = core::iter::once((hop.chunk, ctx.hop));
    let plan = ChunkPlan::new(route).ok_or(TranslateError::Internal)?;
    let session = &*ctx.session;
    let state = &mut *ctx.state;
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
    let DownWalk {
        mut stacks,
        rebuilt,
        out,
    } = ctx.down_walk();
    item_packet(hop.stacks, route, &mut stacks, rebuilt, frame.body, out)?;
    Ok(Handled::Done)
}

pub fn walk_after_leading_var_int<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    hovers: &Hovers,
    rules: &StackRules,
) -> Result<Handled, TranslateError> {
    let layouts = c.hop.down.from;
    let target = c.target()?;
    let packet = layouts
        .packet(ConnectionState::Game, PacketSide::Clientbound, frame.id)
        .ok_or(TranslateError::Internal)?;
    let Layout::Record([Layout::VarInt, tail @ ..]) = &packet.layout else {
        return Err(TranslateError::Internal);
    };
    let tail = Layout::Record(tail);
    let DownWalk { stacks, out, .. } = c.down_walk();
    let mut degraded = 0;
    out.edit(target, frame.body, |e| {
        let leading = e.read::<VarInt>()?;
        e.remove(&leading)?;
        degraded = walk(layouts, &tail, hovers, rules, stacks, e)?;
        Ok(())
    })?;
    c.session.count_degraded(degraded);
    Ok(Handled::Done)
}

fn edited_layout(hop: &HopContext, phase: Phase, id: i32) -> Option<&'static PacketLayout> {
    let state = match phase {
        Phase::Login => ConnectionState::Login,
        Phase::Configuration => ConnectionState::Configuration,
        Phase::Game => ConnectionState::Game,
    };
    hop.down
        .from
        .packet(state, PacketSide::Clientbound, id)
        .filter(|packet| packet.edited)
}

fn leaves<S>(
    hop: &Hop<S>,
    ctx: &mut Ctx<'_, S>,
    phase: Phase,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let layouts = ctx.hop.down.from;
    let Some(packet) = edited_layout(ctx.hop, phase, frame.id) else {
        return Ok(Handled::Pass);
    };
    let plan = ctx.hop.plans.down(phase);
    let Ok(target) = renumber(plan, frame.id) else {
        return Ok(Handled::Pass);
    };
    let DownWalk { stacks, out, .. } = ctx.down_walk();
    let mut degraded = 0;
    let changed = out.edit_changed(target, frame.body, |e| {
        degraded = walk(layouts, &packet.layout, hop.hovers, hop.stacks, stacks, e)?;
        Ok(())
    })?;
    if changed {
        ctx.session.count_degraded(degraded);
    }
    Ok(Handled::edited(changed))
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
    let target = renumber(plan, frame.id)?;
    ctx.out.copy(target, frame.body)?;
    Ok(Translated::Written)
}
