use mcrs_minecraft_protocol_translation_core::SessionState;
#[cfg(feature = "oldest-777")]
use mcrs_minecraft_protocol_translation_core::{HopContext, Records};
#[cfg(feature = "oldest-777")]
use mcrs_minecraft_protocol_translation_rules::Ctx;

#[derive(Clone, Debug)]
pub struct Session {
    pub shared: SessionState,
    pub states: HopStates,
}

#[derive(Clone, Debug, Default)]
pub struct HopStates {
    #[cfg(feature = "oldest-777")]
    v777: mcrs_minecraft_protocol_translation_777::State,
    #[cfg(feature = "oldest-776")]
    v776: mcrs_minecraft_protocol_translation_776::State,
    #[cfg(feature = "oldest-775")]
    v775: (),
    #[cfg(feature = "oldest-774")]
    v774: mcrs_minecraft_protocol_translation_774::State,
    #[cfg(feature = "oldest-773")]
    v773: mcrs_minecraft_protocol_translation_773::State,
    #[cfg(feature = "oldest-772")]
    v772: mcrs_minecraft_protocol_translation_772::State,
    #[cfg(feature = "oldest-771")]
    v771: (),
}

impl HopStates {
    pub(crate) fn leave_game(&mut self) {
        #[cfg(feature = "oldest-774")]
        self.v774.leave_game();
        #[cfg(feature = "oldest-773")]
        self.v773.leave_game();
    }
}

impl Session {
    #[must_use]
    pub fn new(shared: SessionState) -> Self {
        Self {
            shared,
            states: HopStates::default(),
        }
    }

    #[cfg(feature = "oldest-777")]
    pub(crate) fn v777<'c>(
        &'c mut self,
        hop: &'c HopContext,
        out: Records<'c>,
    ) -> Ctx<'c, mcrs_minecraft_protocol_translation_777::State> {
        Ctx {
            hop,
            session: &mut self.shared,
            state: &mut self.states.v777,
            out,
        }
    }

    #[cfg(feature = "oldest-776")]
    pub(crate) fn v776<'c>(
        &'c mut self,
        hop: &'c HopContext,
        out: Records<'c>,
    ) -> Ctx<'c, mcrs_minecraft_protocol_translation_776::State> {
        Ctx {
            hop,
            session: &mut self.shared,
            state: &mut self.states.v776,
            out,
        }
    }

    #[cfg(feature = "oldest-775")]
    pub(crate) fn v775<'c>(&'c mut self, hop: &'c HopContext, out: Records<'c>) -> Ctx<'c, ()> {
        Ctx {
            hop,
            session: &mut self.shared,
            state: &mut self.states.v775,
            out,
        }
    }
}

impl Session {
    #[cfg(feature = "oldest-774")]
    pub(crate) fn v774<'c>(
        &'c mut self,
        hop: &'c HopContext,
        out: Records<'c>,
    ) -> Ctx<'c, mcrs_minecraft_protocol_translation_774::State> {
        Ctx {
            hop,
            session: &mut self.shared,
            state: &mut self.states.v774,
            out,
        }
    }
}

impl Session {
    #[cfg(feature = "oldest-773")]
    pub(crate) fn v773<'c>(
        &'c mut self,
        hop: &'c HopContext,
        out: Records<'c>,
    ) -> Ctx<'c, mcrs_minecraft_protocol_translation_773::State> {
        Ctx {
            hop,
            session: &mut self.shared,
            state: &mut self.states.v773,
            out,
        }
    }
}

impl Session {
    #[cfg(feature = "oldest-772")]
    pub(crate) fn v772<'c>(
        &'c mut self,
        hop: &'c HopContext,
        out: Records<'c>,
    ) -> Ctx<'c, mcrs_minecraft_protocol_translation_772::State> {
        Ctx {
            hop,
            session: &mut self.shared,
            state: &mut self.states.v772,
            out,
        }
    }
}

impl Session {
    #[cfg(feature = "oldest-771")]
    pub(crate) fn v771<'c>(&'c mut self, hop: &'c HopContext, out: Records<'c>) -> Ctx<'c, ()> {
        Ctx {
            hop,
            session: &mut self.shared,
            state: &mut self.states.v771,
            out,
        }
    }
}
