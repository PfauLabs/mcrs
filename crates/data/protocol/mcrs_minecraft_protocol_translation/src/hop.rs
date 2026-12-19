use mcrs_minecraft_protocol::EndpointProfile;
use mcrs_minecraft_protocol_translation_core::{Schema, SessionState, Settings};

use crate::chain::HopRules;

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
];

#[cfg(feature = "oldest-777")]
const RULES_777: HopRules = HopRules {
    down: mcrs_minecraft_protocol_translation_777::down,
    session_down: mcrs_minecraft_protocol_translation_777::session_down,
    up: mcrs_minecraft_protocol_translation_777::up,
    session_scope: mcrs_minecraft_protocol_translation_777::session_scope,
    level_end: None,
};

#[cfg(feature = "oldest-776")]
const RULES_776: HopRules = HopRules {
    down: mcrs_minecraft_protocol_translation_776::down,
    session_down: mcrs_minecraft_protocol_translation_776::session_down,
    up: mcrs_minecraft_protocol_translation_776::up,
    session_scope: mcrs_minecraft_protocol_translation_776::session_scope,
    level_end: None,
};

#[cfg(feature = "oldest-775")]
const RULES_775: HopRules = HopRules {
    down: mcrs_minecraft_protocol_translation_775::down,
    session_down: mcrs_minecraft_protocol_translation_775::session_down,
    up: mcrs_minecraft_protocol_translation_775::up,
    session_scope: mcrs_minecraft_protocol_translation_775::session_scope,
    level_end: None,
};

#[cfg(feature = "oldest-774")]
const RULES_774: HopRules = HopRules {
    down: mcrs_minecraft_protocol_translation_774::down,
    session_down: mcrs_minecraft_protocol_translation_774::session_down,
    up: mcrs_minecraft_protocol_translation_774::up,
    session_scope: mcrs_minecraft_protocol_translation_774::session_scope,
    level_end: None,
};

#[cfg(feature = "oldest-773")]
const RULES_773: HopRules = HopRules {
    down: mcrs_minecraft_protocol_translation_773::down,
    session_down: mcrs_minecraft_protocol_translation_773::session_down,
    up: mcrs_minecraft_protocol_translation_773::up,
    session_scope: mcrs_minecraft_protocol_translation_773::session_scope,
    level_end: None,
};

#[cfg(feature = "oldest-772")]
const RULES_772: HopRules = HopRules {
    down: mcrs_minecraft_protocol_translation_772::down,
    session_down: mcrs_minecraft_protocol_translation_772::session_down,
    up: mcrs_minecraft_protocol_translation_772::up,
    session_scope: mcrs_minecraft_protocol_translation_772::session_scope,
    level_end: Some(mcrs_minecraft_protocol_translation_772::level_end),
};

impl Hop {
    #[must_use]
    pub fn of(profile: &EndpointProfile) -> Option<Hop> {
        COMPILED.iter().copied().find(|hop| {
            hop.profile()
                .is_some_and(|own| own.protocol() == profile.protocol())
        })
    }

    #[must_use]
    pub fn oldest(admit_incomplete: bool) -> Option<Hop> {
        COMPILED
            .iter()
            .rev()
            .copied()
            .find(|hop| hop.profile().is_some() && (admit_incomplete || hop.complete()))
    }

    #[must_use]
    pub fn complete(self) -> bool {
        match self {
            #[cfg(feature = "oldest-777")]
            Self::V777 => mcrs_minecraft_protocol_translation_777::complete(),
            #[cfg(feature = "oldest-776")]
            Self::V776 => {
                mcrs_minecraft_protocol_translation_777::complete()
                    && mcrs_minecraft_protocol_translation_776::complete()
            }
            #[cfg(feature = "oldest-775")]
            Self::V775 => {
                mcrs_minecraft_protocol_translation_777::complete()
                    && mcrs_minecraft_protocol_translation_776::complete()
                    && mcrs_minecraft_protocol_translation_775::complete()
            }
            #[cfg(feature = "oldest-774")]
            Self::V774 => {
                mcrs_minecraft_protocol_translation_777::complete()
                    && mcrs_minecraft_protocol_translation_776::complete()
                    && mcrs_minecraft_protocol_translation_775::complete()
                    && mcrs_minecraft_protocol_translation_774::complete()
            }
            #[cfg(feature = "oldest-773")]
            Self::V773 => {
                mcrs_minecraft_protocol_translation_777::complete()
                    && mcrs_minecraft_protocol_translation_776::complete()
                    && mcrs_minecraft_protocol_translation_775::complete()
                    && mcrs_minecraft_protocol_translation_774::complete()
                    && mcrs_minecraft_protocol_translation_773::complete()
            }
            #[cfg(feature = "oldest-772")]
            Self::V772 => {
                mcrs_minecraft_protocol_translation_777::complete()
                    && mcrs_minecraft_protocol_translation_776::complete()
                    && mcrs_minecraft_protocol_translation_775::complete()
                    && mcrs_minecraft_protocol_translation_774::complete()
                    && mcrs_minecraft_protocol_translation_773::complete()
                    && mcrs_minecraft_protocol_translation_772::complete()
            }
        }
    }

    #[must_use]
    pub fn profile(self) -> Option<&'static EndpointProfile> {
        match self {
            #[cfg(feature = "oldest-777")]
            Self::V777 => mcrs_minecraft_protocol_translation_777::profile(),
            #[cfg(feature = "oldest-776")]
            Self::V776 => mcrs_minecraft_protocol_translation_776::profile(),
            #[cfg(feature = "oldest-775")]
            Self::V775 => mcrs_minecraft_protocol_translation_775::profile(),
            #[cfg(feature = "oldest-774")]
            Self::V774 => mcrs_minecraft_protocol_translation_774::profile(),
            #[cfg(feature = "oldest-773")]
            Self::V773 => mcrs_minecraft_protocol_translation_773::profile(),
            #[cfg(feature = "oldest-772")]
            Self::V772 => mcrs_minecraft_protocol_translation_772::profile(),
        }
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
        }
    }

    #[must_use]
    pub fn session(self, settings: Settings) -> Option<SessionState> {
        let target = Schema::of(self.profile()?.protocol())?;
        let state = SessionState::new(settings, Schema::native(), target)?;
        (state.hops.len() == self.route().len()).then_some(state)
    }
}
