use alloc::vec::Vec;
use core::mem;

use mcrs_minecraft_protocol::frame::Subjects;
use mcrs_minecraft_protocol::{ConnectionState, PacketSide};
use mcrs_minecraft_protocol_translation_core::{
    Direction, Domain, DownScope, HopContext, Phase, Schema, Transitions, renumber,
};
#[cfg(feature = "oldest-777")]
use mcrs_minecraft_protocol_translation_rules::ChunkPlan;

#[cfg(feature = "oldest-777")]
use crate::entity_data::EntityDataPlan;
#[cfg(feature = "oldest-777")]
use crate::hop::Quarts;
use crate::hop::{Hop, RouteStep};
use crate::introduction::Introduction;
use crate::known_packs::KnownPacks;
#[cfg(feature = "oldest-777")]
use crate::states::HopStates;
use crate::stops::Stops;

#[derive(Clone, Copy, Debug)]
struct PlayScopes {
    any: DownScope,
    players: DownScope,
    introduced: DownScope,
    session: SessionScope,
}

#[derive(Clone, Copy, Debug)]
enum SessionScope {
    Never,
    UnknownSubjects,
    Always,
}

#[derive(Clone, Debug)]
pub struct RouteTable {
    steps: Vec<RouteStep>,
    pub(crate) source_down: Transitions,
    pub(crate) target_down: Transitions,
    pub(crate) target_up: Transitions,
    down: Stops,
    up: Stops,
    play_scopes: Vec<PlayScopes>,
    pub(crate) known_packs: KnownPacks,
    pub(crate) shares_introductions: bool,
    #[cfg(feature = "oldest-777")]
    pub(crate) chunk: ChunkRoute,
    #[cfg(feature = "oldest-777")]
    entity_data: EntityDataPlan,
}

#[cfg(feature = "oldest-777")]
#[derive(Clone, Debug)]
pub(crate) struct ChunkRoute {
    pub(crate) plan: ChunkPlan,
    pub(crate) quarts: Option<Quarts>,
}

#[cfg(feature = "oldest-777")]
impl ChunkRoute {
    fn new(steps: &[RouteStep]) -> Option<Self> {
        let rules = steps.iter().map(|step| ((step.rules.chunk)(), &step.hop));
        Some(Self {
            plan: ChunkPlan::new(rules)?,
            quarts: steps.iter().find_map(|step| (step.rules.quarts)()),
        })
    }
}

impl RouteTable {
    pub(crate) fn of(hop: Hop) -> Option<Self> {
        let target = Schema::of(hop.profile()?.protocol())?;
        let hops = HopContext::route(Schema::native(), target)?;
        let rules = hop.route();
        if hops.len() != rules.len() {
            return None;
        }
        let steps = rules.iter().zip(hops);
        Self::new(
            steps
                .map(|(&rules, hop)| RouteStep { rules, hop })
                .collect(),
        )
    }

    #[must_use]
    pub fn new(steps: Vec<RouteStep>) -> Option<Self> {
        let target = steps.last()?.hop.older;
        let source_down = Transitions::new(Schema::native(), PacketSide::Clientbound)?;
        let play_scopes = play_scopes(&steps, source_down);
        Some(Self {
            source_down,
            target_down: Transitions::new(target, PacketSide::Clientbound)?,
            target_up: Transitions::new(target, PacketSide::Serverbound)?,
            down: Stops::new(&steps, Direction::Down)?,
            up: Stops::new(&steps, Direction::Up)?,
            known_packs: KnownPacks::new(target)?,
            shares_introductions: shares_introductions(&play_scopes),
            #[cfg(feature = "oldest-777")]
            chunk: ChunkRoute::new(&steps)?,
            #[cfg(feature = "oldest-777")]
            entity_data: EntityDataPlan::new(
                steps.iter().map(|step| (step.rules.data_index, &step.hop)),
            )?,
            play_scopes,
            steps,
        })
    }

    #[must_use]
    pub fn steps(&self) -> &[RouteStep] {
        &self.steps
    }

    pub(crate) fn client_holds_entry(&self, registry: &str, name: &str) -> bool {
        !(self.steps.iter()).any(|step| step.hop.newer.adds_core_entry(registry, name))
    }

    pub(crate) fn stops(&self, direction: Direction) -> &Stops {
        match direction {
            Direction::Down => &self.down,
            Direction::Up => &self.up,
        }
    }

    #[cfg(feature = "oldest-777")]
    pub(crate) fn plain_entity_data(&self, states: &mut HopStates) -> Option<&EntityDataPlan> {
        let mut steps = self.steps.iter();
        let held = steps.any(|step| (step.rules.holds_data)(states));
        (!held).then_some(&self.entity_data)
    }

    pub(crate) fn holds_for_writer(&self, phase: Phase, id: i32, subjects: Subjects) -> bool {
        phase == Phase::Game
            && match self.play_scopes(id).map(|scopes| scopes.session) {
                Some(SessionScope::Always) => true,
                Some(SessionScope::UnknownSubjects) => subjects == Subjects::Any,
                Some(SessionScope::Never) | None => false,
            }
    }

    pub(crate) fn play_scope(&self, id: i32, subjects: Subjects) -> Option<DownScope> {
        let scopes = self.play_scopes(id)?;
        Some(match subjects {
            Subjects::Any => scopes.any,
            Subjects::Players => scopes.players,
            Subjects::Introduced => scopes.introduced,
        })
    }

    fn play_scopes(&self, id: i32) -> Option<&PlayScopes> {
        self.play_scopes.get(usize::try_from(id).ok()?)
    }
}

fn shares_introductions(play_scopes: &[PlayScopes]) -> bool {
    Introduction::packets().all(|id| {
        let row = usize::try_from(id).ok();
        let scopes = row.and_then(|row| play_scopes.get(row));
        scopes.is_some_and(|scopes| scopes.introduced == DownScope::Version)
    })
}

fn reaches_session_rule(steps: &[RouteStep], native: i32, subjects: Subjects) -> bool {
    let mut id = native;
    for RouteStep { rules, hop } in steps {
        if (rules.session_scope)(Phase::Game, id, subjects) {
            return true;
        }
        let Ok(next) = renumber(hop.plans.down(Phase::Game), id) else {
            return false;
        };
        id = next;
    }
    false
}

fn session_scope(steps: &[RouteStep], native: i32) -> SessionScope {
    if reaches_session_rule(steps, native, Subjects::Players) {
        SessionScope::Always
    } else if reaches_session_rule(steps, native, Subjects::Any) {
        SessionScope::UnknownSubjects
    } else {
        SessionScope::Never
    }
}

fn play_scopes(steps: &[RouteStep], source: Transitions) -> Vec<PlayScopes> {
    let domain = Domain::Packets(ConnectionState::Game, PacketSide::Clientbound);
    let count = Schema::native().domain_len(domain).unwrap_or_default();
    let mut ids = Vec::new();
    let mut written = Vec::new();
    let mut scope_of = |native: i32, subjects: Subjects| {
        ids.clear();
        ids.push(native);
        let mut scope = if source.changes_play(native, subjects) {
            DownScope::Queue
        } else {
            DownScope::Version
        };
        for RouteStep { rules, hop } in steps {
            written.clear();
            for &id in &ids {
                match (rules.play_scope)(hop, id, subjects, &mut written) {
                    DownScope::Version => {}
                    DownScope::Queue => scope = DownScope::Queue,
                    DownScope::Writer => return DownScope::Writer,
                }
            }
            mem::swap(&mut ids, &mut written);
        }
        scope
    };
    (0..count)
        .filter_map(|native| i32::try_from(native).ok())
        .map(|native| PlayScopes {
            any: scope_of(native, Subjects::Any),
            players: scope_of(native, Subjects::Players),
            introduced: scope_of(native, Subjects::Introduced),
            session: session_scope(steps, native),
        })
        .collect()
}
