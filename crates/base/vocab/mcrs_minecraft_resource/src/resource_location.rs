use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};
use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Copy)]
pub struct ResourceLocation<'a> {
    namespace: &'a str,
    path: &'a str,
}

pub const DEFAULT_NAMESPACE: &str = "minecraft";

fn split_namespace(text: &str) -> (&str, &str) {
    match text.split_once(':') {
        Some(("", path)) => (DEFAULT_NAMESPACE, path),
        Some(parts) => parts,
        None => (DEFAULT_NAMESPACE, text),
    }
}

const fn valid_namespace(bytes: &[u8]) -> bool {
    matches!(bytes, b"minecraft") || !matches!(bytes, b"..") && valid(bytes, NAMESPACE)
}

const fn characters(mut listed: &[u8]) -> u128 {
    let mut characters = 0;
    while let [byte, rest @ ..] = listed {
        characters |= 1 << *byte;
        listed = rest;
    }
    characters
}

const NAMESPACE: u128 = characters(b"abcdefghijklmnopqrstuvwxyz0123456789_.-");
const PATH: u128 = NAMESPACE | characters(b"/");

const fn valid(mut bytes: &[u8], characters: u128) -> bool {
    let mut valid = true;
    while let [byte, rest @ ..] = bytes {
        valid &= byte.is_ascii() & (characters >> (*byte & 127) & 1 == 1);
        bytes = rest;
    }
    valid
}

pub(crate) fn check(namespace: &str, path: &str) -> Result<(), String> {
    if !valid_namespace(namespace.as_bytes()) {
        return Err(format!(
            "Non [a-z0-9_.-] character in namespace of identifier: {namespace}:{path}"
        ));
    }
    if namespace.len() > u16::MAX as usize {
        return Err(format!(
            "Namespace longer than {} bytes in identifier",
            u16::MAX
        ));
    }
    if !valid(path.as_bytes(), PATH) {
        return Err(format!(
            "Non [a-z0-9/._-] character in path of location: {namespace}:{path}"
        ));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StaticLocationError {
    MissingColon,
    NotUtf8,
    EmptyNamespace,
    NamespaceTooLong,
    NamespaceCharacter,
    PathCharacter,
}

impl StaticLocationError {
    pub const fn message(self) -> &'static str {
        match self {
            StaticLocationError::MissingColon => "ResourceLocation must contain ':'",
            StaticLocationError::NotUtf8 => "resource location is not UTF-8",
            StaticLocationError::EmptyNamespace => "resource location namespace must not be empty",
            StaticLocationError::NamespaceTooLong => "resource location namespace is too long",
            StaticLocationError::NamespaceCharacter => {
                "invalid character in resource location namespace (allowed: a-z 0-9 _ . -, not \"..\")"
            }
            StaticLocationError::PathCharacter => {
                "invalid character in resource location path (allowed: a-z 0-9 _ . - /)"
            }
        }
    }
}

impl fmt::Display for StaticLocationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl core::error::Error for StaticLocationError {}

impl ResourceLocation<'static> {
    pub const fn new_static(s: &'static str) -> Result<Self, StaticLocationError> {
        let bytes = s.as_bytes();
        let mut colon = 0;
        let mut rest = bytes;
        while let [byte, tail @ ..] = rest {
            if *byte == b':' {
                break;
            }
            colon += 1;
            rest = tail;
        }
        let Some((namespace_bytes, [b':', path_bytes @ ..])) = bytes.split_at_checked(colon) else {
            return Err(StaticLocationError::MissingColon);
        };
        let (Ok(namespace), Ok(path)) = (
            core::str::from_utf8(namespace_bytes),
            core::str::from_utf8(path_bytes),
        ) else {
            return Err(StaticLocationError::NotUtf8);
        };
        if namespace.is_empty() {
            return Err(StaticLocationError::EmptyNamespace);
        }
        if namespace.len() > u16::MAX as usize {
            return Err(StaticLocationError::NamespaceTooLong);
        }
        if !valid_namespace(namespace.as_bytes()) {
            return Err(StaticLocationError::NamespaceCharacter);
        }
        if !valid(path.as_bytes(), PATH) {
            return Err(StaticLocationError::PathCharacter);
        }
        Ok(ResourceLocation { namespace, path })
    }
}

impl<'a> ResourceLocation<'a> {
    pub fn new(namespace: &'a str, path: &'a str) -> Result<Self, InvalidResourceLocation> {
        check(namespace, path).map_err(|reason| InvalidResourceLocation {
            input: format!("{namespace}:{path}"),
            reason,
        })?;
        Ok(ResourceLocation { namespace, path })
    }

    pub fn read(text: &'a str) -> Result<Self, InvalidResourceLocation> {
        let (namespace, path) = split_namespace(text);
        check(namespace, path).map_err(|reason| InvalidResourceLocation {
            input: text.to_owned(),
            reason,
        })?;
        Ok(ResourceLocation { namespace, path })
    }

    #[must_use]
    pub fn parse(text: &'a str) -> Option<Self> {
        let (namespace, path) = split_namespace(text);
        let valid = namespace.len() <= u16::MAX as usize
            && valid_namespace(namespace.as_bytes())
            && valid(path.as_bytes(), PATH);
        valid.then_some(ResourceLocation { namespace, path })
    }

    pub fn split_unchecked(text: &'a str) -> Self {
        let (namespace, path) = split_namespace(text);
        ResourceLocation { namespace, path }
    }

    pub(crate) const fn from_checked_parts(namespace: &'a str, path: &'a str) -> Self {
        ResourceLocation { namespace, path }
    }

    #[inline]
    pub const fn namespace(self) -> &'a str {
        self.namespace
    }

    #[inline]
    pub const fn path(self) -> &'a str {
        self.path
    }

    pub fn to_buf(self) -> ResourceLocationBuf {
        ResourceLocationBuf::from(self)
    }

    pub const fn len(self) -> usize {
        self.namespace.len() + 1 + self.path.len()
    }

    pub const fn is_empty(self) -> bool {
        false
    }
}

impl<'a> From<&ResourceLocation<'a>> for ResourceLocation<'a> {
    fn from(location: &ResourceLocation<'a>) -> Self {
        *location
    }
}

impl PartialEq for ResourceLocation<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.namespace == other.namespace && self.path == other.path
    }
}

impl Eq for ResourceLocation<'_> {}

impl PartialEq<str> for ResourceLocation<'_> {
    fn eq(&self, other: &str) -> bool {
        other.len() == self.len()
            && other
                .strip_prefix(self.namespace)
                .and_then(|rest| rest.strip_prefix(':'))
                == Some(self.path)
    }
}

impl PartialEq<&str> for ResourceLocation<'_> {
    fn eq(&self, other: &&str) -> bool {
        *self == **other
    }
}

impl Hash for ResourceLocation<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.namespace.hash(state);
        self.path.hash(state);
    }
}

impl PartialOrd for ResourceLocation<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ResourceLocation<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.path, self.namespace).cmp(&(other.path, other.namespace))
    }
}

impl fmt::Display for ResourceLocation<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.namespace)?;
        f.write_str(":")?;
        f.write_str(self.path)
    }
}

impl fmt::Debug for ResourceLocation<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ResourceLocation(\"{}:{}\")", self.namespace, self.path)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("Not a valid resource location: {input} {reason}")]
pub struct InvalidResourceLocation {
    pub input: String,
    pub reason: String,
}

impl Serialize for ResourceLocation<'_> {
    fn serialize<Ser: Serializer>(&self, s: Ser) -> Result<Ser::Ok, Ser::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for ResourceLocation<'de> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Borrowed;

        impl<'de> Visitor<'de> for Borrowed {
            type Value = ResourceLocation<'de>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a borrowed resource location")
            }

            fn visit_borrowed_str<E: de::Error>(self, text: &'de str) -> Result<Self::Value, E> {
                ResourceLocation::read(text).map_err(E::custom)
            }
        }

        d.deserialize_str(Borrowed)
    }
}

#[derive(Clone)]
pub struct ResourceLocationBuf {
    string: Box<str>,
    colon: u16,
}

impl ResourceLocationBuf {
    pub fn new(namespace: &str, path: &str) -> Result<Self, InvalidResourceLocation> {
        ResourceLocation::new(namespace, path).map(Self::from)
    }

    pub fn minecraft(path: &str) -> Result<Self, InvalidResourceLocation> {
        Self::new("minecraft", path)
    }

    pub fn read(text: &str) -> Result<Self, InvalidResourceLocation> {
        ResourceLocation::read(text).map(Self::from)
    }

    #[inline]
    pub fn as_str(&self) -> &str {
        &self.string
    }

    #[inline]
    pub fn namespace(&self) -> &str {
        self.as_location().namespace()
    }

    #[inline]
    pub fn path(&self) -> &str {
        self.as_location().path()
    }

    #[inline]
    pub fn as_location(&self) -> ResourceLocation<'_> {
        let (namespace, path) = self
            .string
            .split_at_checked(usize::from(self.colon))
            .and_then(|(namespace, rest)| Some((namespace, rest.strip_prefix(':')?)))
            .unwrap_or(("", &self.string));
        ResourceLocation::from_checked_parts(namespace, path)
    }
}

impl From<ResourceLocation<'_>> for ResourceLocationBuf {
    fn from(location: ResourceLocation<'_>) -> Self {
        let namespace = location.namespace();
        Self {
            string: [namespace, ":", location.path()].concat().into_boxed_str(),
            colon: u16::try_from(namespace.len()).unwrap_or(u16::MAX),
        }
    }
}

impl<'a> From<&'a ResourceLocationBuf> for ResourceLocation<'a> {
    fn from(location: &'a ResourceLocationBuf) -> Self {
        location.as_location()
    }
}

impl equivalent::Equivalent<ResourceLocationBuf> for ResourceLocation<'_> {
    fn equivalent(&self, key: &ResourceLocationBuf) -> bool {
        *self == key.as_location()
    }
}

impl From<&ResourceLocationBuf> for ResourceLocationBuf {
    fn from(location: &ResourceLocationBuf) -> Self {
        location.clone()
    }
}

impl core::str::FromStr for ResourceLocationBuf {
    type Err = InvalidResourceLocation;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::read(text)
    }
}

impl PartialEq for ResourceLocationBuf {
    fn eq(&self, other: &Self) -> bool {
        self.string == other.string
    }
}

impl Eq for ResourceLocationBuf {}

impl PartialEq<ResourceLocation<'_>> for ResourceLocationBuf {
    fn eq(&self, other: &ResourceLocation<'_>) -> bool {
        self.as_location() == *other
    }
}

impl PartialEq<ResourceLocationBuf> for ResourceLocation<'_> {
    fn eq(&self, other: &ResourceLocationBuf) -> bool {
        *self == other.as_location()
    }
}

impl PartialEq<ResourceLocation<'_>> for &ResourceLocationBuf {
    fn eq(&self, other: &ResourceLocation<'_>) -> bool {
        self.as_location() == *other
    }
}

impl PartialEq<str> for ResourceLocationBuf {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl PartialEq<&str> for ResourceLocationBuf {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl Hash for ResourceLocationBuf {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_location().hash(state);
    }
}

impl PartialOrd for ResourceLocationBuf {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ResourceLocationBuf {
    fn cmp(&self, other: &Self) -> Ordering {
        self.as_location().cmp(&other.as_location())
    }
}

impl fmt::Display for ResourceLocationBuf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.string)
    }
}

impl fmt::Debug for ResourceLocationBuf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ResourceLocation({:?})", &*self.string)
    }
}

impl Serialize for ResourceLocationBuf {
    fn serialize<Ser: Serializer>(&self, s: Ser) -> Result<Ser::Ok, Ser::Error> {
        s.serialize_str(&self.string)
    }
}

impl<'de> Deserialize<'de> for ResourceLocationBuf {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::read(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

#[macro_export]
macro_rules! rl {
    ($s:literal) => {
        const {
            match $crate::ResourceLocation::new_static($s) {
                ::core::result::Result::Ok(location) => location,
                ::core::result::Result::Err(reason) => ::core::panic!("{}", reason.message()),
            }
        }
    };
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use alloc::string::ToString;

    #[test]
    fn a_bare_path_reads_in_the_minecraft_namespace() {
        for (text, namespace, path) in [
            ("alt", "minecraft", "alt"),
            ("block/stone", "minecraft", "block/stone"),
            ("mcrs:alt", "mcrs", "alt"),
            (":alt", "minecraft", "alt"),
        ] {
            let location = ResourceLocation::read(text).unwrap();
            assert_eq!((location.namespace(), location.path()), (namespace, path));
        }
    }

    #[test]
    fn vanilla_character_sets_are_enforced() {
        assert_eq!(
            ResourceLocation::read("MC:alt").unwrap_err().to_string(),
            "Not a valid resource location: MC:alt Non [a-z0-9_.-] character in namespace of identifier: MC:alt"
        );
        assert_eq!(
            ResourceLocation::read("minecraft:Alt")
                .unwrap_err()
                .to_string(),
            "Not a valid resource location: minecraft:Alt Non [a-z0-9/._-] character in path of location: minecraft:Alt"
        );
        assert!(ResourceLocation::read("..:x").is_err());
        assert!(ResourceLocation::read("a:b:c").is_err());
    }

    #[test]
    fn new_static_enforces_the_character_sets() {
        let loc = crate::rl!("a.b-c_1:d/e.f-g_2");
        assert_eq!((loc.namespace(), loc.path()), ("a.b-c_1", "d/e.f-g_2"));
        for bad in [
            "alt",
            ":alt",
            "MC:alt",
            "minecraft:Alt",
            "a:b:c",
            "a/b:c",
            "..:alt",
        ] {
            assert!(ResourceLocation::new_static(bad).is_err(), "{bad}");
        }
        assert_eq!(crate::rl!("minecraft:").path(), "");
    }

    #[test]
    fn a_namespace_longer_than_the_offset_type_is_refused() {
        let namespace = "a".repeat(u16::MAX as usize + 1);
        assert!(ResourceLocation::read(&format!("{namespace}:x")).is_err());
        assert!(ResourceLocation::new(&namespace, "x").is_err());
        let longest = "a".repeat(u16::MAX as usize);
        let text = format!("{longest}:x");
        let kept = ResourceLocation::read(&text).unwrap();
        assert_eq!((kept.namespace().len(), kept.path()), (longest.len(), "x"));
    }

    #[test]
    fn a_borrowed_and_an_owned_location_are_one_value() {
        use core::hash::BuildHasher;
        let hasher = std::hash::RandomState::new();
        let bare = ResourceLocation::read("stone").unwrap();
        let owned = ResourceLocationBuf::read("minecraft:stone").unwrap();
        assert_eq!(bare, crate::rl!("minecraft:stone"));
        assert_eq!(owned, bare);
        assert_eq!(hasher.hash_one(bare), hasher.hash_one(&owned));
        assert_eq!(
            bare.cmp(&crate::rl!("minecraft:stone")),
            owned.as_location().cmp(&crate::rl!("minecraft:stone"))
        );
        assert!(bare == "minecraft:stone" && bare != "stone");
    }

    #[test]
    fn locations_order_by_path_then_namespace() {
        for (first, second) in [
            (crate::rl!("z:a"), crate::rl!("a:b")),
            (crate::rl!("a:x"), crate::rl!("b:x")),
            (crate::rl!("m:a"), crate::rl!("m:a_b")),
            (crate::rl!("m:a/b"), crate::rl!("m:a_b")),
        ] {
            assert!(first < second, "{first} sorts before {second}");
            assert!(first.to_buf() < second.to_buf(), "{first} as owned");
        }
    }

    #[test]
    fn the_sizes_stay_pinned() {
        assert_eq!(size_of::<ResourceLocation<'_>>(), 32, "two &str");
        assert_eq!(
            size_of::<ResourceLocationBuf>(),
            24,
            "a Box<str> and the colon"
        );
    }

    #[test]
    fn json_round_trips_the_canonical_text_in_both_forms() {
        for text in ["stone", "minecraft:stone", "mcrs:block/alt"] {
            let owned = ResourceLocationBuf::read(text).unwrap();
            let json = serde_json::to_string(&owned).unwrap();
            assert_eq!(
                serde_json::from_str::<ResourceLocationBuf>(&json).unwrap(),
                owned
            );
            let borrowed: ResourceLocation<'_> = serde_json::from_str(&json).unwrap();
            assert_eq!(borrowed, owned);
            assert_eq!(serde_json::to_string(&borrowed).unwrap(), json);
        }
    }
}
