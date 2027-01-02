use alloc::vec::Vec;

use mcrs_minecraft_protocol::EndpointProfile;
use mcrs_minecraft_protocol::frame::{Subjects, Translated};
use mcrs_minecraft_protocol_translation_core::{
    Direction, DownScope, Frame, HopContext, Phase, Records, SessionState, TranslateError,
};
#[cfg(feature = "oldest-777")]
use mcrs_minecraft_protocol_translation_rules::ChunkRules;

#[cfg(feature = "oldest-777")]
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
#[cfg(feature = "oldest-777")]
use mcrs_voxel::SectionPos;

#[cfg(feature = "oldest-777")]
use crate::states::HopState;
use crate::states::HopStates;
#[cfg(feature = "oldest-769")]
use mcrs_minecraft_protocol_translation_769 as hop769;
#[cfg(feature = "oldest-770")]
use mcrs_minecraft_protocol_translation_770 as hop770;
#[cfg(feature = "oldest-771")]
use mcrs_minecraft_protocol_translation_771 as hop771;
#[cfg(feature = "oldest-772")]
use mcrs_minecraft_protocol_translation_772 as hop772;
#[cfg(feature = "oldest-773")]
use mcrs_minecraft_protocol_translation_773 as hop773;
#[cfg(feature = "oldest-774")]
use mcrs_minecraft_protocol_translation_774 as hop774;
#[cfg(feature = "oldest-775")]
use mcrs_minecraft_protocol_translation_775 as hop775;
#[cfg(feature = "oldest-776")]
use mcrs_minecraft_protocol_translation_776 as hop776;
#[cfg(feature = "oldest-777")]
use mcrs_minecraft_protocol_translation_777 as hop777;
#[cfg(feature = "oldest-777")]
use mcrs_minecraft_protocol_translation_rules as rules;
#[cfg(feature = "oldest-777")]
use mcrs_minecraft_protocol_translation_rules::Ctx;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Hop {
    #[cfg(feature = "oldest-777")]
    V777,
    #[cfg(feature = "oldest-776")]
    V776,
    #[cfg(feature = "oldest-775")]
    V775,
    #[cfg(feature = "oldest-774")]
    V774,
    #[cfg(feature = "oldest-773")]
    V773,
    #[cfg(feature = "oldest-772")]
    V772,
    #[cfg(feature = "oldest-771")]
    V771,
    #[cfg(feature = "oldest-770")]
    V770,
    #[cfg(feature = "oldest-769")]
    V769,
}

const COMPILED: &[Hop] = &[
    #[cfg(feature = "oldest-777")]
    Hop::V777,
    #[cfg(feature = "oldest-776")]
    Hop::V776,
    #[cfg(feature = "oldest-775")]
    Hop::V775,
    #[cfg(feature = "oldest-774")]
    Hop::V774,
    #[cfg(feature = "oldest-773")]
    Hop::V773,
    #[cfg(feature = "oldest-772")]
    Hop::V772,
    #[cfg(feature = "oldest-771")]
    Hop::V771,
    #[cfg(feature = "oldest-770")]
    Hop::V770,
    #[cfg(feature = "oldest-769")]
    Hop::V769,
];

pub type Stage = fn(
    &HopContext,
    &mut SessionState,
    &mut HopStates,
    Phase,
    Frame<'_>,
    Records<'_>,
    &mut Vec<u8>,
) -> Result<Translated, TranslateError>;

pub type LevelEnd = fn(
    &HopContext,
    &mut SessionState,
    &mut HopStates,
    Records<'_>,
    &mut Vec<u8>,
) -> Result<(), TranslateError>;

#[cfg(feature = "oldest-777")]
pub type Quarts = fn(
    &SessionState,
    &mut HopStates,
    SectionPos,
    &mut &[u8],
    &mut Vec<u8>,
) -> Result<(), TranslateError>;

pub type PlayScope = fn(&HopContext, i32, Subjects, &mut Vec<i32>) -> DownScope;

#[derive(Clone, Copy, Debug)]
pub struct HopRules {
    pub profile: fn() -> Option<&'static EndpointProfile>,
    pub down: Stage,
    pub up: Stage,
    pub stops: fn(&HopContext, Direction, Phase, i32) -> bool,
    pub session_scope: fn(Phase, i32, Subjects) -> bool,
    pub play_scope: PlayScope,
    #[cfg(feature = "oldest-777")]
    pub chunk: fn() -> ChunkRules,
    #[cfg(feature = "oldest-777")]
    pub quarts: fn() -> Option<Quarts>,
    #[cfg(feature = "oldest-777")]
    pub data_index: fn(EntityType, u8) -> Option<u8>,
    #[cfg(feature = "oldest-777")]
    pub holds_data: fn(&mut HopStates) -> bool,
    pub level_end: Option<LevelEnd>,
}

#[derive(Clone, Copy, Debug)]
pub struct RouteStep {
    pub rules: HopRules,
    pub hop: HopContext,
}

pub(crate) fn step_at(steps: &[RouteStep], direction: Direction, at: usize) -> Option<&RouteStep> {
    match direction {
        Direction::Down => steps.get(at),
        Direction::Up => steps.iter().rev().nth(at),
    }
}

#[cfg(feature = "oldest-777")]
trait HopTable {
    type State: Default + PartialEq + 'static;

    const LEVEL_END: Option<LevelEnd> = None;

    fn hop() -> &'static rules::Hop<Self::State>;

    fn state(states: &mut HopStates) -> &mut HopState<Self::State>;
}

#[cfg(feature = "oldest-777")]
impl HopRules {
    const fn of<T: HopTable>() -> Self {
        Self {
            profile: || EndpointProfile::of(T::hop().protocol),
            down: |hop, shared, states, phase, frame, out, rebuilt| {
                T::state(states).run(|state| {
                    let mut ctx = Ctx::new(hop, shared, state, out, rebuilt);
                    rules::down(T::hop(), &mut ctx, phase, frame)
                })
            },
            up: |hop, shared, states, phase, frame, out, rebuilt| {
                T::state(states).run(|state| {
                    let mut ctx = Ctx::new(hop, shared, state, out, rebuilt);
                    rules::up(T::hop(), &mut ctx, phase, frame)
                })
            },
            stops: |hop, direction, phase, id| T::hop().stops(hop, direction, phase, id),
            session_scope: |phase, id, subjects| T::hop().is_session(phase, id, subjects),
            play_scope: |hop, id, subjects, written| {
                T::hop().play_scope(hop, id, subjects, written)
            },
            chunk: || T::hop().chunk,
            quarts: || T::hop().quarts.map(|_| quarts::<T> as Quarts),
            data_index: |kind, index| (T::hop().entity_data.index)(kind, index),
            holds_data: |states| T::state(states).is(T::hop().entity_data.holds),
            level_end: T::LEVEL_END,
        }
    }
}

#[cfg(feature = "oldest-777")]
fn quarts<T: HopTable>(
    session: &SessionState,
    states: &mut HopStates,
    at: SectionPos,
    input: &mut &[u8],
    out: &mut Vec<u8>,
) -> Result<(), TranslateError> {
    let walk = T::hop().quarts.ok_or(TranslateError::Internal)?;
    T::state(states).run(|state| walk(session, state, at, input, out))
}

#[cfg(feature = "oldest-777")]
struct V777;

#[cfg(feature = "oldest-777")]
impl HopTable for V777 {
    type State = hop777::State;

    fn hop() -> &'static rules::Hop<Self::State> {
        &hop777::HOP
    }

    fn state(states: &mut HopStates) -> &mut HopState<Self::State> {
        &mut states.v777
    }
}

#[cfg(feature = "oldest-776")]
struct V776;

#[cfg(feature = "oldest-776")]
impl HopTable for V776 {
    type State = hop776::State;

    fn hop() -> &'static rules::Hop<Self::State> {
        &hop776::HOP
    }

    fn state(states: &mut HopStates) -> &mut HopState<Self::State> {
        &mut states.v776
    }
}

#[cfg(feature = "oldest-775")]
struct V775;

#[cfg(feature = "oldest-775")]
impl HopTable for V775 {
    type State = ();

    fn hop() -> &'static rules::Hop<Self::State> {
        &hop775::HOP
    }

    fn state(states: &mut HopStates) -> &mut HopState<Self::State> {
        &mut states.stateless
    }
}

#[cfg(feature = "oldest-774")]
struct V774;

#[cfg(feature = "oldest-774")]
impl HopTable for V774 {
    type State = hop774::State;

    fn hop() -> &'static rules::Hop<Self::State> {
        &hop774::HOP
    }

    fn state(states: &mut HopStates) -> &mut HopState<Self::State> {
        &mut states.v774
    }
}

#[cfg(feature = "oldest-773")]
struct V773;

#[cfg(feature = "oldest-773")]
impl HopTable for V773 {
    type State = hop773::State;

    const LEVEL_END: Option<LevelEnd> = Some(|_, _, states, _, _| {
        states.v773.edit(hop773::State::level_end);
        Ok(())
    });

    fn hop() -> &'static rules::Hop<Self::State> {
        &hop773::HOP
    }

    fn state(states: &mut HopStates) -> &mut HopState<Self::State> {
        &mut states.v773
    }
}

#[cfg(feature = "oldest-772")]
struct V772;

#[cfg(feature = "oldest-772")]
impl HopTable for V772 {
    type State = hop772::State;

    const LEVEL_END: Option<LevelEnd> = Some(|hop, shared, states, out, rebuilt| {
        states
            .v772
            .run(|state| hop772::level_end(&mut Ctx::new(hop, shared, state, out, rebuilt)))
    });

    fn hop() -> &'static rules::Hop<Self::State> {
        &hop772::HOP
    }

    fn state(states: &mut HopStates) -> &mut HopState<Self::State> {
        &mut states.v772
    }
}

#[cfg(feature = "oldest-771")]
struct V771;

#[cfg(feature = "oldest-771")]
impl HopTable for V771 {
    type State = ();

    fn hop() -> &'static rules::Hop<Self::State> {
        &hop771::HOP
    }

    fn state(states: &mut HopStates) -> &mut HopState<Self::State> {
        &mut states.stateless
    }
}

#[cfg(feature = "oldest-770")]
struct V770;

#[cfg(feature = "oldest-770")]
impl HopTable for V770 {
    type State = hop770::State;

    const LEVEL_END: Option<LevelEnd> = Some(|_, _, states, _, _| {
        states.v770.edit(hop770::State::forget_entities);
        Ok(())
    });

    fn hop() -> &'static rules::Hop<Self::State> {
        &hop770::HOP
    }

    fn state(states: &mut HopStates) -> &mut HopState<Self::State> {
        &mut states.v770
    }
}

#[cfg(feature = "oldest-769")]
struct V769;

#[cfg(feature = "oldest-769")]
impl HopTable for V769 {
    type State = hop769::State;

    const LEVEL_END: Option<LevelEnd> = Some(|_, _, states, _, _| {
        states.v769.edit(hop769::State::forget_entities);
        Ok(())
    });

    fn hop() -> &'static rules::Hop<Self::State> {
        &hop769::HOP
    }

    fn state(states: &mut HopStates) -> &mut HopState<Self::State> {
        &mut states.v769
    }
}

const ROUTE: &[HopRules] = &[
    #[cfg(feature = "oldest-777")]
    HopRules::of::<V777>(),
    #[cfg(feature = "oldest-776")]
    HopRules::of::<V776>(),
    #[cfg(feature = "oldest-775")]
    HopRules::of::<V775>(),
    #[cfg(feature = "oldest-774")]
    HopRules::of::<V774>(),
    #[cfg(feature = "oldest-773")]
    HopRules::of::<V773>(),
    #[cfg(feature = "oldest-772")]
    HopRules::of::<V772>(),
    #[cfg(feature = "oldest-771")]
    HopRules::of::<V771>(),
    #[cfg(feature = "oldest-770")]
    HopRules::of::<V770>(),
    #[cfg(feature = "oldest-769")]
    HopRules::of::<V769>(),
];

impl Hop {
    #[must_use]
    pub(crate) fn of(profile: &EndpointProfile) -> Option<Hop> {
        COMPILED.iter().copied().find(|hop| {
            hop.profile()
                .is_some_and(|own| own.protocol() == profile.protocol())
        })
    }

    pub(crate) fn compiled() -> impl Iterator<Item = Hop> {
        COMPILED.iter().copied()
    }

    #[must_use]
    pub(crate) fn oldest() -> Option<Hop> {
        COMPILED
            .iter()
            .rev()
            .copied()
            .find(|hop| hop.profile().is_some())
    }

    #[must_use]
    pub fn profile(self) -> Option<&'static EndpointProfile> {
        self.route().last().and_then(|rules| (rules.profile)())
    }

    #[must_use]
    pub fn route(self) -> &'static [HopRules] {
        ROUTE.get(..=self as usize).unwrap_or_default()
    }
}
