use mcrs_minecraft_environment_key::environment_attribute_keys::EnvironmentAttribute;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnvironmentRead<T> {
    pub attribute: EnvironmentAttribute,
    pub positional: bool,
    pub default: T,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EnvironmentNumber {
    Int(i32),
    Float(f32),
}
