use bevy_app::App;
use bevy_ecs::resource::Resource;
use mcrs_minecraft_engine_item::RegisterError;

use crate::RequestSource;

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
