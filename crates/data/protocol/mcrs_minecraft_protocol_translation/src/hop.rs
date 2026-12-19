use mcrs_minecraft_protocol::EndpointProfile;
use mcrs_minecraft_protocol_translation_core::{Schema, SessionState, Settings};

use crate::chain::HopRules;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Hop {
    #[cfg(feature = "oldest-777")]
    V777,
}

const COMPILED: &[Hop] = &[
    #[cfg(feature = "oldest-777")]
    Hop::V777,
];

#[cfg(feature = "oldest-777")]
const RULES_777: HopRules = HopRules {
    down: mcrs_minecraft_protocol_translation_777::down,
    session_down: mcrs_minecraft_protocol_translation_777::session_down,
    up: mcrs_minecraft_protocol_translation_777::up,
    session_scope: mcrs_minecraft_protocol_translation_777::session_scope,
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
        }
    }

    #[must_use]
    pub fn profile(self) -> Option<&'static EndpointProfile> {
        match self {
            #[cfg(feature = "oldest-777")]
            Self::V777 => mcrs_minecraft_protocol_translation_777::profile(),
        }
    }

    #[must_use]
    pub fn route(self) -> &'static [HopRules] {
        match self {
            #[cfg(feature = "oldest-777")]
            Self::V777 => &[RULES_777],
        }
    }

    #[must_use]
    pub fn session(self, settings: Settings) -> Option<SessionState> {
        let target = Schema::of(self.profile()?.protocol())?;
        let state = SessionState::new(settings, Schema::native(), target)?;
        (state.hops.len() == self.route().len()).then_some(state)
    }
}
