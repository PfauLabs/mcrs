use mcrs_minecraft_protocol::EndpointProfile;
use mcrs_minecraft_protocol_translation_core::{Schema, SessionState, Settings};

use crate::chain::HopRules;
use crate::session::Session;
#[cfg(feature = "oldest-777")]
use mcrs_minecraft_protocol::frame::Translated;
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
use mcrs_minecraft_protocol_translation_core::{Frame, HopContext, Phase, Records, TranslateError};
#[cfg(feature = "oldest-777")]
use mcrs_minecraft_protocol_translation_rules as rules;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
];

#[cfg(feature = "oldest-777")]
const RULES_777: HopRules = HopRules {
    profile: || EndpointProfile::of(hop777::HOP.protocol),
    down: down_777,
    up: |hop, session, phase, frame, out| {
        rules::up(&hop777::HOP, &mut session.v777(hop, out), phase, frame)
    },
    session_scope: |phase, id| hop777::HOP.is_session(phase, id),
    level_end: None,
};

#[cfg(feature = "oldest-777")]
fn down_777(
    hop: &HopContext,
    session: &mut Session,
    phase: Phase,
    frame: Frame<'_>,
    out: Records<'_>,
) -> Result<Translated, TranslateError> {
    rules::down(&hop777::HOP, &mut session.v777(hop, out), phase, frame)
}

#[cfg(feature = "oldest-776")]
const RULES_776: HopRules = HopRules {
    profile: || EndpointProfile::of(hop776::HOP.protocol),
    down: down_776,
    up: |hop, session, phase, frame, out| {
        rules::up(&hop776::HOP, &mut session.v776(hop, out), phase, frame)
    },
    session_scope: |phase, id| hop776::HOP.is_session(phase, id),
    level_end: None,
};

#[cfg(feature = "oldest-776")]
fn down_776(
    hop: &HopContext,
    session: &mut Session,
    phase: Phase,
    frame: Frame<'_>,
    out: Records<'_>,
) -> Result<Translated, TranslateError> {
    rules::down(&hop776::HOP, &mut session.v776(hop, out), phase, frame)
}

#[cfg(feature = "oldest-775")]
const RULES_775: HopRules = HopRules {
    profile: || EndpointProfile::of(hop775::HOP.protocol),
    down: down_775,
    up: |hop, session, phase, frame, out| {
        rules::up(&hop775::HOP, &mut session.v775(hop, out), phase, frame)
    },
    session_scope: |phase, id| hop775::HOP.is_session(phase, id),
    level_end: None,
};

#[cfg(feature = "oldest-775")]
fn down_775(
    hop: &HopContext,
    session: &mut Session,
    phase: Phase,
    frame: Frame<'_>,
    out: Records<'_>,
) -> Result<Translated, TranslateError> {
    rules::down(&hop775::HOP, &mut session.v775(hop, out), phase, frame)
}

#[cfg(feature = "oldest-774")]
const RULES_774: HopRules = HopRules {
    profile: || EndpointProfile::of(hop774::HOP.protocol),
    down: down_774,
    up: |hop, session, phase, frame, out| {
        rules::up(&hop774::HOP, &mut session.v774(hop, out), phase, frame)
    },
    session_scope: |phase, id| hop774::HOP.is_session(phase, id),
    level_end: None,
};

#[cfg(feature = "oldest-774")]
fn down_774(
    hop: &HopContext,
    session: &mut Session,
    phase: Phase,
    frame: Frame<'_>,
    out: Records<'_>,
) -> Result<Translated, TranslateError> {
    rules::down(&hop774::HOP, &mut session.v774(hop, out), phase, frame)
}

#[cfg(feature = "oldest-773")]
const RULES_773: HopRules = HopRules {
    profile: || EndpointProfile::of(hop773::HOP.protocol),
    down: down_773,
    up: |hop, session, phase, frame, out| {
        rules::up(&hop773::HOP, &mut session.v773(hop, out), phase, frame)
    },
    session_scope: |phase, id| hop773::HOP.is_session(phase, id),
    level_end: None,
};

#[cfg(feature = "oldest-773")]
fn down_773(
    hop: &HopContext,
    session: &mut Session,
    phase: Phase,
    frame: Frame<'_>,
    out: Records<'_>,
) -> Result<Translated, TranslateError> {
    rules::down(&hop773::HOP, &mut session.v773(hop, out), phase, frame)
}

#[cfg(feature = "oldest-772")]
const RULES_772: HopRules = HopRules {
    profile: || EndpointProfile::of(hop772::HOP.protocol),
    down: down_772,
    up: |hop, session, phase, frame, out| {
        rules::up(&hop772::HOP, &mut session.v772(hop, out), phase, frame)
    },
    session_scope: |phase, id| hop772::HOP.is_session(phase, id),
    level_end: Some(|hop, session, out| hop772::level_end(&mut session.v772(hop, out))),
};

#[cfg(feature = "oldest-772")]
fn down_772(
    hop: &HopContext,
    session: &mut Session,
    phase: Phase,
    frame: Frame<'_>,
    out: Records<'_>,
) -> Result<Translated, TranslateError> {
    rules::down(&hop772::HOP, &mut session.v772(hop, out), phase, frame)
}

#[cfg(feature = "oldest-771")]
const RULES_771: HopRules = HopRules {
    profile: || EndpointProfile::of(hop771::HOP.protocol),
    down: down_771,
    up: |hop, session, phase, frame, out| {
        rules::up(&hop771::HOP, &mut session.v771(hop, out), phase, frame)
    },
    session_scope: |phase, id| hop771::HOP.is_session(phase, id),
    level_end: Some(|hop, session, out| hop772::level_end(&mut session.v772(hop, out))),
};

#[cfg(feature = "oldest-771")]
fn down_771(
    hop: &HopContext,
    session: &mut Session,
    phase: Phase,
    frame: Frame<'_>,
    out: Records<'_>,
) -> Result<Translated, TranslateError> {
    rules::down(&hop771::HOP, &mut session.v771(hop, out), phase, frame)
}

impl Hop {
    #[must_use]
    pub fn of(profile: &EndpointProfile) -> Option<Hop> {
        COMPILED.iter().copied().find(|hop| {
            hop.profile()
                .is_some_and(|own| own.protocol() == profile.protocol())
        })
    }

    #[must_use]
    pub fn oldest() -> Option<Hop> {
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
        match self {
            #[cfg(feature = "oldest-777")]
            Self::V777 => &[RULES_777],
            #[cfg(feature = "oldest-776")]
            Self::V776 => &[RULES_777, RULES_776],
            #[cfg(feature = "oldest-775")]
            Self::V775 => &[RULES_777, RULES_776, RULES_775],
            #[cfg(feature = "oldest-774")]
            Self::V774 => &[RULES_777, RULES_776, RULES_775, RULES_774],
            #[cfg(feature = "oldest-773")]
            Self::V773 => &[RULES_777, RULES_776, RULES_775, RULES_774, RULES_773],
            #[cfg(feature = "oldest-772")]
            Self::V772 => &[
                RULES_777, RULES_776, RULES_775, RULES_774, RULES_773, RULES_772,
            ],
            #[cfg(feature = "oldest-771")]
            Self::V771 => &[
                RULES_777, RULES_776, RULES_775, RULES_774, RULES_773, RULES_772, RULES_771,
            ],
        }
    }

    #[must_use]
    pub fn session(self, settings: Settings) -> Option<Session> {
        let target = Schema::of(self.profile()?.protocol())?;
        let state = SessionState::new(settings, Schema::native(), target)?;
        (state.hops.len() == self.route().len()).then(|| Session::new(state))
    }
}
