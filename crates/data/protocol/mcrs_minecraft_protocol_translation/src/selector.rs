use alloc::boxed::Box;
use alloc::vec::Vec;

use mcrs_minecraft_core::Baked;
use mcrs_minecraft_protocol::EndpointProfile;
use mcrs_minecraft_protocol::frame::TransformSelector;
use mcrs_minecraft_protocol_translation_core::{CorePack, SessionState, Settings};

use crate::hop::Hop;
use crate::route::RouteTable;
use crate::session::Session;
use crate::transform::Transform;

#[derive(Clone, Debug)]
pub struct Selector {
    template: SessionState,
    tables: Vec<(Hop, Baked<RouteTable>)>,
}

impl Default for Selector {
    fn default() -> Self {
        Self::from(Settings::default())
    }
}

impl From<Settings> for Selector {
    fn from(settings: Settings) -> Self {
        Self {
            template: SessionState::new(settings),
            tables: Hop::compiled()
                .filter_map(|hop| Some((hop, Baked::new(RouteTable::of(hop)?))))
                .collect(),
        }
    }
}

impl Selector {
    #[must_use]
    pub fn with_hashed_seed(mut self, hashed_seed: i64) -> Self {
        self.template.settings = self.template.settings.with_hashed_seed(hashed_seed);
        self
    }

    #[must_use]
    pub fn with_entity_cap(mut self, entity_cap: usize) -> Self {
        self.template.settings = self.template.settings.with_entity_cap(entity_cap);
        self
    }

    #[must_use]
    pub fn with_client_core_pack(mut self) -> Self {
        self.template.settings = self.template.settings.with_core_pack(CorePack::OfClient);
        self
    }

    #[must_use]
    pub fn session(&self, hop: Hop) -> Option<Session> {
        let (_, table) = self.tables.iter().find(|(own, _)| *own == hop)?;
        Some(Session::new(self.template.clone(), table.clone()))
    }
}

impl TransformSelector for Selector {
    type Transform = Transform;

    fn select(&self, profile: &'static EndpointProfile) -> Option<Transform> {
        if core::ptr::eq(profile, EndpointProfile::NATIVE) {
            return Some(Transform::Native);
        }
        let hop = Hop::of(profile)?;
        let session = self.session(hop)?;
        Some(Transform::Translated(hop, Box::new(session), None))
    }

    fn oldest(&self) -> &'static EndpointProfile {
        Hop::oldest()
            .and_then(Hop::profile)
            .unwrap_or(EndpointProfile::NATIVE)
    }
}
