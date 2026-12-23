use core::error::Error;
use core::fmt;

use mcrs_minecraft_codec::{BoundedString, OwnedStringTooLong};

use crate::ProfileError;

pub type PlayerName = BoundedString<16>;

pub(crate) fn player_name(text: &str) -> Result<PlayerName, ProfileError<'_>> {
    check_player_name(text)?;
    Ok(BoundedString(text.to_owned()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ProfileNameError {
    TooLong(OwnedStringTooLong),
    DisallowedCharacters(String),
}

impl fmt::Display for ProfileNameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLong(error) => error.fmt(f),
            Self::DisallowedCharacters(name) => ProfileError::DisallowedNameCharacters(name).fmt(f),
        }
    }
}

impl Error for ProfileNameError {}

pub(crate) fn owned_player_name(text: String) -> Result<PlayerName, ProfileNameError> {
    let name = PlayerName::new(text).map_err(ProfileNameError::TooLong)?;
    if has_disallowed_characters(&name.0) {
        return Err(ProfileNameError::DisallowedCharacters(name.0));
    }
    Ok(name)
}

fn has_disallowed_characters(text: &str) -> bool {
    text.chars().any(|c| c <= ' ' || c >= '\x7f')
}

pub(crate) fn check_player_name(text: &str) -> Result<(), ProfileError<'_>> {
    BoundedString::<16>::check(text)?;
    if has_disallowed_characters(text) {
        return Err(ProfileError::DisallowedNameCharacters(text));
    }
    Ok(())
}
