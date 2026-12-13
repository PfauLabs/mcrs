use core::fmt;

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackVersion {
    pub resource_major: u32,
    pub resource_minor: u32,
    pub data_major: u32,
    pub data_minor: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Version<S = &'static str> {
    pub id: S,
    pub name: S,
    pub world_version: i32,
    pub series_id: S,
    pub protocol_version: i32,
    pub pack_version: PackVersion,
    pub build_time: S,
    pub java_component: S,
    pub java_version: u32,
    pub stable: bool,
    pub use_editor: bool,
}

pub const VERSION_JSON: &str = include_str!("../../../../../assets/minecraft/version.json");

pub const VERSION: Version = include!(concat!(env!("OUT_DIR"), "/version.rs"));

#[derive(Debug)]
pub enum CorpusVersionError {
    Mismatch {
        found: String,
        expected: &'static str,
    },
    NotJson {
        source: serde_json::Error,
        expected: &'static str,
    },
}

impl fmt::Display for CorpusVersionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CorpusVersionError::Mismatch { found, expected } => write!(
                f,
                "the corpus version.json (id {found}) is not the version.json this build embeds (id {expected})"
            ),
            CorpusVersionError::NotJson { source, expected } => write!(
                f,
                "the corpus version.json does not parse ({source}); this build embeds id {expected}"
            ),
        }
    }
}

impl core::error::Error for CorpusVersionError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            CorpusVersionError::Mismatch { .. } => None,
            CorpusVersionError::NotJson { source, .. } => Some(source),
        }
    }
}

pub fn check_corpus_version(corpus: &[u8]) -> Result<(), CorpusVersionError> {
    if VERSION_JSON.as_bytes() == corpus {
        return Ok(());
    }
    let expected = VERSION.id;
    Err(match serde_json::from_slice::<Version<String>>(corpus) {
        Ok(version) => CorpusVersionError::Mismatch {
            found: version.id,
            expected,
        },
        Err(source) => CorpusVersionError::NotJson { source, expected },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn replaced(from: &str, to: &str) -> String {
        let text = VERSION_JSON.replace(from, to);
        assert_ne!(text, VERSION_JSON, "{from} is not in the file");
        text
    }

    #[test]
    fn only_the_embedded_bytes_pass_and_another_id_is_refused_naming_both_ids() {
        assert!(check_corpus_version(VERSION_JSON.as_bytes()).is_ok());
        let other = replaced(VERSION.id, "other-id");
        let message = check_corpus_version(other.as_bytes())
            .unwrap_err()
            .to_string();
        assert!(message.contains("other-id"), "{message}");
        assert!(message.contains(VERSION.id), "{message}");
    }

    #[test]
    fn a_difference_in_whitespace_alone_is_refused() {
        for suffix in [" ", "\n"] {
            let padded = format!("{VERSION_JSON}{suffix}");
            let message = check_corpus_version(padded.as_bytes())
                .unwrap_err()
                .to_string();
            assert_eq!(message.matches(VERSION.id).count(), 2, "{message}");
        }
    }

    #[test]
    fn an_unparsable_corpus_is_refused_naming_the_embedded_id() {
        let message = check_corpus_version(b"not json").unwrap_err().to_string();
        assert!(message.contains("does not parse"), "{message}");
        assert!(message.contains(VERSION.id), "{message}");
    }
}
