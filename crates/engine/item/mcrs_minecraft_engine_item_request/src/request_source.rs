use bevy_app::App;
use bevy_ecs::resource::Resource;
use core::fmt;
use mcrs_minecraft_engine_item::RegisterError;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RequestSource(pub(crate) u16);

impl fmt::Display for RequestSource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

pub trait RequestSourceAppExt {
    fn allocate_request_source(&mut self) -> Result<RequestSource, RegisterError>;
}

impl RequestSourceAppExt for App {
    fn allocate_request_source(&mut self) -> Result<RequestSource, RegisterError> {
        let mut sources = self.world_mut().get_resource_or_init::<RequestSources>();
        sources.allocate()
    }
}

#[derive(Resource, Default)]
struct RequestSources {
    next: u16,
}

impl RequestSources {
    fn allocate(&mut self) -> Result<RequestSource, RegisterError> {
        let source = RequestSource(self.next);
        self.next = self
            .next
            .checked_add(1)
            .ok_or(RegisterError::SourcesExhausted)?;
        Ok(source)
    }
}
