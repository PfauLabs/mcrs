use alloc::boxed::Box;

use mcrs_minecraft_protocol::EndpointProfile;
use mcrs_minecraft_protocol::frame::TransformSelector;
use mcrs_minecraft_protocol_translation_core::Settings;

use crate::hop::Hop;
use crate::transform::Transform;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selector {
    settings: Settings,
    admit_incomplete: bool,
}

impl Selector {
    #[must_use]
    pub fn with_incomplete_routes(self, admit: bool) -> Self {
        Self {
            admit_incomplete: admit,
            ..self
        }
    }

    #[must_use]
    pub fn with_hashed_seed(self, hashed_seed: i64) -> Self {
        Self {
            settings: self.settings.with_hashed_seed(hashed_seed),
            ..self
        }
    }

    #[must_use]
    pub fn with_entity_cap(self, entity_cap: usize) -> Self {
        Self {
            settings: self.settings.with_entity_cap(entity_cap),
            ..self
        }
    }
}

impl TransformSelector for Selector {
    type Transform = Transform;

    fn select(&self, profile: &'static EndpointProfile) -> Option<Transform> {
        if core::ptr::eq(profile, EndpointProfile::NATIVE) {
            return Some(Transform::Native);
        }
        let hop = Hop::of(profile)?;
        if !self.admit_incomplete && !hop.complete() {
            return None;
        }
        let session = hop.session(self.settings)?;
        Some(Transform::Translated(hop, Box::new(session), None))
    }

    fn oldest(&self) -> &'static EndpointProfile {
        Hop::oldest(self.admit_incomplete)
            .and_then(Hop::profile)
            .unwrap_or(EndpointProfile::NATIVE)
    }
}
