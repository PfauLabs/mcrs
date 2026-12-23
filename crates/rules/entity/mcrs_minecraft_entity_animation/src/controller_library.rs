use std::collections::HashMap;

use mcrs_minecraft_pack_file::{JsonObject, PackFileError, read_objects};

#[derive(Clone, Debug, Default)]
pub struct ControllerLibrary {
    controllers: HashMap<String, JsonObject>,
}

impl ControllerLibrary {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_file(&mut self, text: &str) -> Result<(), PackFileError> {
        read_objects(
            text,
            "animation_controllers",
            &mut self.controllers,
            JsonObject::clone,
        )
    }

    #[must_use]
    pub fn get(&self, identifier: &str) -> Option<&JsonObject> {
        self.controllers.get(identifier)
    }
}
