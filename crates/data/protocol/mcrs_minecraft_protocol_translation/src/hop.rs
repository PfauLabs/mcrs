use mcrs_minecraft_protocol::{EndpointProfile, PacketSide};
use mcrs_minecraft_protocol_translation_core::{HopContext, Schema, Transitions};

use crate::chain::{HopRules, play_scopes, shares_introductions};
use crate::session::RouteTable;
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

#[cfg(feature = "oldest-777")]
const RULES_777: HopRules = HopRules {
    profile: || EndpointProfile::of(hop777::HOP.protocol),
    down: |hop, shared, states, phase, frame, out, rebuilt| {
        rules::down(
            &hop777::HOP,
            &mut Ctx::new(hop, shared, &mut states.v777, out, rebuilt),
            phase,
            frame,
        )
    },
    up: |hop, shared, states, phase, frame, out, rebuilt| {
        rules::up(
            &hop777::HOP,
            &mut Ctx::new(hop, shared, &mut states.v777, out, rebuilt),
            phase,
            frame,
        )
    },
    session_scope: |phase, id, subjects| hop777::HOP.is_session(phase, id, subjects),
    play_scope: |hop, id, subjects, written| hop777::HOP.play_scope(hop, id, subjects, written),
    level_end: None,
};

#[cfg(feature = "oldest-776")]
const RULES_776: HopRules = HopRules {
    profile: || EndpointProfile::of(hop776::HOP.protocol),
    down: |hop, shared, states, phase, frame, out, rebuilt| {
        rules::down(
            &hop776::HOP,
            &mut Ctx::new(hop, shared, &mut states.v776, out, rebuilt),
            phase,
            frame,
        )
    },
    up: |hop, shared, states, phase, frame, out, rebuilt| {
        rules::up(
            &hop776::HOP,
            &mut Ctx::new(hop, shared, &mut states.v776, out, rebuilt),
            phase,
            frame,
        )
    },
    session_scope: |phase, id, subjects| hop776::HOP.is_session(phase, id, subjects),
    play_scope: |hop, id, subjects, written| hop776::HOP.play_scope(hop, id, subjects, written),
    level_end: None,
};

#[cfg(feature = "oldest-775")]
const RULES_775: HopRules = HopRules {
    profile: || EndpointProfile::of(hop775::HOP.protocol),
    down: |hop, shared, _, phase, frame, out, rebuilt| {
        rules::down(
            &hop775::HOP,
            &mut Ctx::new(hop, shared, &mut (), out, rebuilt),
            phase,
            frame,
        )
    },
    up: |hop, shared, _, phase, frame, out, rebuilt| {
        rules::up(
            &hop775::HOP,
            &mut Ctx::new(hop, shared, &mut (), out, rebuilt),
            phase,
            frame,
        )
    },
    session_scope: |phase, id, subjects| hop775::HOP.is_session(phase, id, subjects),
    play_scope: |hop, id, subjects, written| hop775::HOP.play_scope(hop, id, subjects, written),
    level_end: None,
};

#[cfg(feature = "oldest-774")]
const RULES_774: HopRules = HopRules {
    profile: || EndpointProfile::of(hop774::HOP.protocol),
    down: |hop, shared, states, phase, frame, out, rebuilt| {
        rules::down(
            &hop774::HOP,
            &mut Ctx::new(hop, shared, &mut states.v774, out, rebuilt),
            phase,
            frame,
        )
    },
    up: |hop, shared, states, phase, frame, out, rebuilt| {
        rules::up(
            &hop774::HOP,
            &mut Ctx::new(hop, shared, &mut states.v774, out, rebuilt),
            phase,
            frame,
        )
    },
    session_scope: |phase, id, subjects| hop774::HOP.is_session(phase, id, subjects),
    play_scope: |hop, id, subjects, written| hop774::HOP.play_scope(hop, id, subjects, written),
    level_end: None,
};

#[cfg(feature = "oldest-773")]
const RULES_773: HopRules = HopRules {
    profile: || EndpointProfile::of(hop773::HOP.protocol),
    down: |hop, shared, states, phase, frame, out, rebuilt| {
        rules::down(
            &hop773::HOP,
            &mut Ctx::new(hop, shared, &mut states.v773, out, rebuilt),
            phase,
            frame,
        )
    },
    up: |hop, shared, states, phase, frame, out, rebuilt| {
        rules::up(
            &hop773::HOP,
            &mut Ctx::new(hop, shared, &mut states.v773, out, rebuilt),
            phase,
            frame,
        )
    },
    session_scope: |phase, id, subjects| hop773::HOP.is_session(phase, id, subjects),
    play_scope: |hop, id, subjects, written| hop773::HOP.play_scope(hop, id, subjects, written),
    level_end: Some(|_, _, states, _, _| {
        states.v773.level_end();
        Ok(())
    }),
};

#[cfg(feature = "oldest-772")]
const RULES_772: HopRules = HopRules {
    profile: || EndpointProfile::of(hop772::HOP.protocol),
    down: |hop, shared, states, phase, frame, out, rebuilt| {
        rules::down(
            &hop772::HOP,
            &mut Ctx::new(hop, shared, &mut states.v772, out, rebuilt),
            phase,
            frame,
        )
    },
    up: |hop, shared, states, phase, frame, out, rebuilt| {
        rules::up(
            &hop772::HOP,
            &mut Ctx::new(hop, shared, &mut states.v772, out, rebuilt),
            phase,
            frame,
        )
    },
    session_scope: |phase, id, subjects| hop772::HOP.is_session(phase, id, subjects),
    play_scope: |hop, id, subjects, written| hop772::HOP.play_scope(hop, id, subjects, written),
    level_end: Some(|hop, shared, states, out, rebuilt| {
        hop772::level_end(&mut Ctx::new(hop, shared, &mut states.v772, out, rebuilt))
    }),
};

#[cfg(feature = "oldest-771")]
const RULES_771: HopRules = HopRules {
    profile: || EndpointProfile::of(hop771::HOP.protocol),
    down: |hop, shared, _, phase, frame, out, rebuilt| {
        rules::down(
            &hop771::HOP,
            &mut Ctx::new(hop, shared, &mut (), out, rebuilt),
            phase,
            frame,
        )
    },
    up: |hop, shared, _, phase, frame, out, rebuilt| {
        rules::up(
            &hop771::HOP,
            &mut Ctx::new(hop, shared, &mut (), out, rebuilt),
            phase,
            frame,
        )
    },
    session_scope: |phase, id, subjects| hop771::HOP.is_session(phase, id, subjects),
    play_scope: |hop, id, subjects, written| hop771::HOP.play_scope(hop, id, subjects, written),
    level_end: None,
};

#[cfg(feature = "oldest-770")]
const RULES_770: HopRules = HopRules {
    profile: || EndpointProfile::of(hop770::HOP.protocol),
    down: |hop, shared, states, phase, frame, out, rebuilt| {
        rules::down(
            &hop770::HOP,
            &mut Ctx::new(hop, shared, &mut states.v770, out, rebuilt),
            phase,
            frame,
        )
    },
    up: |hop, shared, states, phase, frame, out, rebuilt| {
        rules::up(
            &hop770::HOP,
            &mut Ctx::new(hop, shared, &mut states.v770, out, rebuilt),
            phase,
            frame,
        )
    },
    session_scope: |phase, id, subjects| hop770::HOP.is_session(phase, id, subjects),
    play_scope: |hop, id, subjects, written| hop770::HOP.play_scope(hop, id, subjects, written),
    level_end: Some(|_, _, states, _, _| {
        states.v770.forget_entities();
        Ok(())
    }),
};

#[cfg(feature = "oldest-769")]
const RULES_769: HopRules = HopRules {
    profile: || EndpointProfile::of(hop769::HOP.protocol),
    down: |hop, shared, states, phase, frame, out, rebuilt| {
        rules::down(
            &hop769::HOP,
            &mut Ctx::new(hop, shared, &mut states.v769, out, rebuilt),
            phase,
            frame,
        )
    },
    up: |hop, shared, states, phase, frame, out, rebuilt| {
        rules::up(
            &hop769::HOP,
            &mut Ctx::new(hop, shared, &mut states.v769, out, rebuilt),
            phase,
            frame,
        )
    },
    session_scope: |phase, id, subjects| hop769::HOP.is_session(phase, id, subjects),
    play_scope: |hop, id, subjects, written| hop769::HOP.play_scope(hop, id, subjects, written),
    level_end: Some(|_, _, states, _, _| {
        states.v769.forget_entities();
        Ok(())
    }),
};

const ROUTE: &[HopRules] = &[
    #[cfg(feature = "oldest-777")]
    RULES_777,
    #[cfg(feature = "oldest-776")]
    RULES_776,
    #[cfg(feature = "oldest-775")]
    RULES_775,
    #[cfg(feature = "oldest-774")]
    RULES_774,
    #[cfg(feature = "oldest-773")]
    RULES_773,
    #[cfg(feature = "oldest-772")]
    RULES_772,
    #[cfg(feature = "oldest-771")]
    RULES_771,
    #[cfg(feature = "oldest-770")]
    RULES_770,
    #[cfg(feature = "oldest-769")]
    RULES_769,
];

impl Hop {
    #[must_use]
    pub fn of(profile: &EndpointProfile) -> Option<Hop> {
        COMPILED.iter().copied().find(|hop| {
            hop.profile()
                .is_some_and(|own| own.protocol() == profile.protocol())
        })
    }

    pub(crate) fn compiled() -> impl Iterator<Item = Hop> {
        COMPILED.iter().copied()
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
        ROUTE.get(..=self as usize).unwrap_or_default()
    }

    #[must_use]
    pub(crate) fn table(self) -> Option<RouteTable> {
        let target = Schema::of(self.profile()?.protocol())?;
        let hops = HopContext::route(Schema::native(), target)?;
        let source = Transitions::new(Schema::native(), PacketSide::Clientbound)?;
        let route = self.route();
        (hops.len() == route.len()).then(|| {
            let play_scopes = play_scopes(route, &hops, source);
            RouteTable {
                shares_introductions: shares_introductions(&play_scopes),
                play_scopes,
                hops,
            }
        })
    }
}
