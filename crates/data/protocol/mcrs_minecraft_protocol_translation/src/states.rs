#[cfg(feature = "oldest-777")]
use alloc::boxed::Box;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HopStates {
    #[cfg(feature = "oldest-775")]
    pub(crate) stateless: HopState<()>,
    #[cfg(feature = "oldest-777")]
    pub(crate) v777: HopState<mcrs_minecraft_protocol_translation_777::State>,
    #[cfg(feature = "oldest-776")]
    pub(crate) v776: HopState<mcrs_minecraft_protocol_translation_776::State>,
    #[cfg(feature = "oldest-774")]
    pub(crate) v774: HopState<mcrs_minecraft_protocol_translation_774::State>,
    #[cfg(feature = "oldest-773")]
    pub(crate) v773: HopState<mcrs_minecraft_protocol_translation_773::State>,
    #[cfg(feature = "oldest-772")]
    pub(crate) v772: HopState<mcrs_minecraft_protocol_translation_772::State>,
    #[cfg(feature = "oldest-770")]
    pub(crate) v770: HopState<mcrs_minecraft_protocol_translation_770::State>,
    #[cfg(feature = "oldest-769")]
    pub(crate) v769: HopState<mcrs_minecraft_protocol_translation_769::State>,
}

impl HopStates {
    pub(crate) fn leave_game(&mut self) {
        #[cfg(feature = "oldest-777")]
        self.v777
            .edit(mcrs_minecraft_protocol_translation_777::State::leave_game);
        #[cfg(feature = "oldest-776")]
        self.v776
            .edit(mcrs_minecraft_protocol_translation_776::State::leave_game);
        #[cfg(feature = "oldest-774")]
        self.v774
            .edit(mcrs_minecraft_protocol_translation_774::State::leave_game);
        #[cfg(feature = "oldest-773")]
        self.v773
            .edit(mcrs_minecraft_protocol_translation_773::State::leave_game);
        #[cfg(feature = "oldest-772")]
        self.v772
            .edit(mcrs_minecraft_protocol_translation_772::State::leave_game);
        #[cfg(feature = "oldest-770")]
        self.v770
            .edit(mcrs_minecraft_protocol_translation_770::State::forget_entities);
        #[cfg(feature = "oldest-769")]
        self.v769
            .edit(mcrs_minecraft_protocol_translation_769::State::leave_game);
    }
}

#[cfg(feature = "oldest-777")]
#[derive(Debug)]
pub(crate) struct HopState<S>(Option<Box<S>>);

#[cfg(feature = "oldest-777")]
impl<S: Default + PartialEq> HopState<S> {
    fn held(&self) -> Option<&S> {
        self.0.as_deref().filter(|state| **state != S::default())
    }

    pub(crate) fn is(&self, rule: impl FnOnce(&S) -> bool) -> bool {
        self.0.as_deref().is_some_and(rule)
    }

    pub(crate) fn edit(&mut self, rule: impl FnOnce(&mut S)) {
        if let Some(state) = &mut self.0 {
            rule(state);
        }
    }

    pub(crate) fn run<R>(&mut self, rule: impl FnOnce(&mut S) -> R) -> R {
        if let Some(state) = &mut self.0 {
            return rule(state);
        }
        let mut fresh = S::default();
        let value = rule(&mut fresh);
        if fresh != S::default() {
            self.0 = Some(Box::new(fresh));
        }
        value
    }
}

#[cfg(feature = "oldest-777")]
impl<S> Default for HopState<S> {
    fn default() -> Self {
        Self(None)
    }
}

#[cfg(feature = "oldest-777")]
impl<S: Clone + Default + PartialEq> Clone for HopState<S> {
    fn clone(&self) -> Self {
        Self(self.held().cloned().map(Box::new))
    }
}

#[cfg(feature = "oldest-777")]
impl<S: Default + PartialEq> PartialEq for HopState<S> {
    fn eq(&self, other: &Self) -> bool {
        self.held() == other.held()
    }
}
