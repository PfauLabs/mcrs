use alloc::string::String;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outgoing {
    Chat(String),
    Command { line: String, signing: Signing },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signing {
    Unsigned,
    Signed,
}
