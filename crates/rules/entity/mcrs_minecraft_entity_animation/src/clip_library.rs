use std::collections::HashMap;

use mcrs_minecraft_pack_file::{JsonObject, PackFileError, read_objects};

#[derive(Clone, Debug, Default)]
pub struct ClipLibrary {
    clips: HashMap<String, JsonObject>,
}

impl ClipLibrary {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_file(&mut self, text: &str) -> Result<(), PackFileError> {
        read_objects(text, "animations", &mut self.clips, JsonObject::clone)
    }

    #[must_use]
    pub fn get(&self, identifier: &str) -> Option<&JsonObject> {
        self.clips.get(identifier)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.clips.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.clips.is_empty()
    }
}
