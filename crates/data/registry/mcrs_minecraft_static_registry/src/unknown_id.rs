use core::fmt;
use std::format;
use std::string::String;

pub fn unknown_id(registry: impl fmt::Display, id: u16) -> String {
    format!("registry {registry} has no id {id}")
}
