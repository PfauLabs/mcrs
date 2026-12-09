use std::collections::HashMap;

pub const EN_US: &str = "minecraft/lang/en_us.json";

const PROTECTED_PREFIXES: [&str; 2] = ["menu.custom_options", "menu.custom_screen_info"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackOrigin {
    Vanilla,
    Other,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Language(HashMap<String, String>);

impl Language {
    pub fn from_json(bytes: &[u8]) -> Result<Self, serde_json::Error> {
        serde_json::from_slice(bytes).map(Self)
    }

    pub fn overlay(
        &mut self,
        bytes: &[u8],
        origin: PackOrigin,
    ) -> Result<Vec<String>, serde_json::Error> {
        let incoming: HashMap<String, String> = serde_json::from_slice(bytes)?;
        let mut rejected = Vec::new();
        for (key, value) in incoming {
            let protected = PROTECTED_PREFIXES
                .iter()
                .any(|prefix| key.starts_with(prefix));
            if protected && origin == PackOrigin::Other {
                rejected.push(key);
            } else {
                self.0.insert(key, value);
            }
        }
        rejected.sort();
        Ok(rejected)
    }

    #[must_use]
    pub fn contains(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }

    #[must_use]
    pub fn find(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(String::as_str)
    }

    #[must_use]
    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.0.get(key).map_or(key, String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_that_is_not_vanilla_cannot_set_the_dialog_chrome_keys() {
        let file = br#"{"menu.custom_options.extra":"x","menu.custom_screen_info.input.tooltip":"y","Menu.custom_options":"z","menu.custom_other":"w"}"#;
        let mut other = Language::default();
        let rejected = other.overlay(file, PackOrigin::Other).unwrap();
        assert_eq!(
            rejected,
            [
                "menu.custom_options.extra",
                "menu.custom_screen_info.input.tooltip"
            ]
        );
        assert!(!other.contains("menu.custom_options.extra"));
        assert!(other.contains("Menu.custom_options") && other.contains("menu.custom_other"));
        let mut vanilla = Language::default();
        assert!(
            vanilla
                .overlay(file, PackOrigin::Vanilla)
                .unwrap()
                .is_empty()
        );
        assert_eq!(vanilla.find("menu.custom_options.extra"), Some("x"));
    }
}
