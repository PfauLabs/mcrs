use alloc::format;
use alloc::string::String;
use core::fmt;

#[must_use]
pub fn unknown_entry(registry: impl fmt::Display, location: impl fmt::Display) -> String {
    format!("Unknown registry key in ResourceKey[minecraft:root / {registry}]: {location}")
}
