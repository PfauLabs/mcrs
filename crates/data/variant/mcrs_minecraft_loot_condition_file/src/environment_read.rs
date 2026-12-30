use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;
use serde::{Serialize, Serializer};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnvironmentRead<T> {
    pub attribute: EnvironmentAttribute,
    pub positional: bool,
    pub default: T,
}

impl<T> Serialize for EnvironmentRead<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.attribute.serialize(serializer)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EnvironmentNumber {
    Int(i32),
    Float(f32),
}
