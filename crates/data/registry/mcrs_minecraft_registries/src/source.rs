use std::borrow::Cow;

use mcrs_minecraft_datapack::Typed;
use mcrs_minecraft_nbt::NbtTag;

pub enum Source<'s> {
    File { path: &'s str, bytes: Cow<'s, [u8]> },
    Typed(Typed),
    Sent(&'s NbtTag),
    Known(Vec<u8>),
}

impl<'s> Source<'s> {
    pub(crate) fn file(&self) -> Option<&'s str> {
        match self {
            Source::File { path, .. } => Some(path),
            Source::Typed(_) | Source::Sent(_) | Source::Known(_) => None,
        }
    }
}
