use crate::signing::Signing;
use alloc::string::String;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outgoing {
    Chat(String),
    Command { line: String, signing: Signing },
}
