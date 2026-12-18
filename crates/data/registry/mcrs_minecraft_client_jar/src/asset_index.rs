#[cfg(not(target_family = "wasm"))]
use std::collections::HashMap;
#[cfg(not(target_family = "wasm"))]
use std::fs;
use std::path::Path;
#[cfg(not(target_family = "wasm"))]
use std::path::PathBuf;

#[cfg(not(target_family = "wasm"))]
use serde::Deserialize;

#[cfg(not(target_family = "wasm"))]
const PREFERRED_INDEX: &str = "36.json";
#[cfg(not(target_family = "wasm"))]
const LANG_PREFIX: &str = "minecraft/lang/";
#[cfg(not(target_family = "wasm"))]
const JSON_SUFFIX: &str = ".json";

#[cfg(not(target_family = "wasm"))]
#[derive(Deserialize)]
struct IndexFile {
    objects: HashMap<String, IndexEntry>,
}

#[cfg(not(target_family = "wasm"))]
#[derive(Deserialize)]
struct IndexEntry {
    hash: String,
}

#[derive(Clone, Debug)]
pub struct LocalAssetIndex {
    #[cfg(not(target_family = "wasm"))]
    objects_dir: PathBuf,
    #[cfg(not(target_family = "wasm"))]
    objects: HashMap<String, String>,
}

impl LocalAssetIndex {
    #[must_use]
    pub fn discover() -> Option<Self> {
        #[cfg(target_family = "wasm")]
        {
            None
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let roots = default_asset_roots();
            discover_in_roots(&roots)
        }
    }

    #[must_use]
    pub fn from_root(assets_root: &Path, index_name: &str) -> Option<Self> {
        #[cfg(target_family = "wasm")]
        {
            let _ = (assets_root, index_name);
            None
        }
        #[cfg(not(target_family = "wasm"))]
        {
            if !is_safe_index_name(index_name) {
                return None;
            }
            let file_name = if index_name.ends_with(JSON_SUFFIX) {
                index_name.to_owned()
            } else {
                format!("{index_name}{JSON_SUFFIX}")
            };
            let index_path = assets_root.join("indexes").join(file_name);
            let bytes = fs::read(index_path).ok()?;
            let parsed: IndexFile = serde_json::from_slice(&bytes).ok()?;
            let objects = parsed
                .objects
                .into_iter()
                .filter(|(path, entry)| is_safe_logical_path(path) && is_valid_hash(&entry.hash))
                .map(|(path, entry)| (path, entry.hash))
                .collect();
            Some(Self {
                objects_dir: assets_root.join("objects"),
                objects,
            })
        }
    }

    #[must_use]
    pub fn read_object(&self, logical_path: &str) -> Option<Vec<u8>> {
        #[cfg(target_family = "wasm")]
        {
            let _ = logical_path;
            None
        }
        #[cfg(not(target_family = "wasm"))]
        {
            if !is_safe_logical_path(logical_path) {
                return None;
            }
            let hash = self.objects.get(logical_path)?;
            if !is_valid_hash(hash) {
                return None;
            }
            let prefix = hash.get(..2)?;
            let object_path = self.objects_dir.join(prefix).join(hash);
            fs::read(object_path).ok()
        }
    }

    #[must_use]
    pub fn language_codes(&self) -> Vec<String> {
        #[cfg(target_family = "wasm")]
        {
            Vec::new()
        }
        #[cfg(not(target_family = "wasm"))]
        {
            let mut codes: Vec<String> = self
                .objects
                .keys()
                .filter_map(|path| language_code_from_path(path))
                .map(str::to_owned)
                .collect();
            codes.sort_unstable();
            codes.dedup();
            codes
        }
    }
}

#[cfg(not(target_family = "wasm"))]
fn default_asset_roots() -> Vec<PathBuf> {
    [crate::native::prism_launcher_dir(), crate::official_dir()]
        .into_iter()
        .flatten()
        .map(|dir| dir.join("assets"))
        .collect()
}

#[cfg(not(target_family = "wasm"))]
fn discover_in_roots(roots: &[PathBuf]) -> Option<LocalAssetIndex> {
    for root in roots {
        if let Some(index) = LocalAssetIndex::from_root(root, PREFERRED_INDEX) {
            return Some(index);
        }
    }
    let mut numeric_candidates: Vec<(u32, &Path, String)> = Vec::new();
    for root in roots {
        let Ok(entries) = fs::read_dir(root.join("indexes")) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(file_name) = entry.file_name().into_string() else {
                continue;
            };
            let Some(stem) = file_name.strip_suffix(JSON_SUFFIX) else {
                continue;
            };
            if let Ok(number) = stem.parse::<u32>() {
                numeric_candidates.push((number, root.as_path(), file_name));
            }
        }
    }
    numeric_candidates.sort_unstable_by_key(|candidate| std::cmp::Reverse(candidate.0));
    for (_, root, file_name) in numeric_candidates {
        if let Some(index) = LocalAssetIndex::from_root(root, &file_name) {
            return Some(index);
        }
    }
    None
}

#[cfg(not(target_family = "wasm"))]
fn is_safe_index_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains('\0')
        && name != "."
        && name != ".."
        && !name.contains("..")
}

#[cfg(not(target_family = "wasm"))]
fn is_safe_logical_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && !path.contains('\0')
        && path
            .split('/')
            .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

#[cfg(not(target_family = "wasm"))]
fn is_valid_hash(hash: &str) -> bool {
    hash.len() >= 2 && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(not(target_family = "wasm"))]
fn language_code_from_path(path: &str) -> Option<&str> {
    let code = path.strip_prefix(LANG_PREFIX)?.strip_suffix(JSON_SUFFIX)?;
    let valid = !code.is_empty()
        && code
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
    valid.then_some(code)
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("mcrs_asset_index-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_file(path: &Path, bytes: &[u8]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn local_asset_index_handles_missing_or_corrupt_json_gracefully() {
        let root = scratch("missing_or_corrupt");
        assert!(LocalAssetIndex::from_root(&root.join("nope"), "36.json").is_none());
        assert!(LocalAssetIndex::from_root(&root, "36.json").is_none());

        write_file(&root.join("indexes/36.json"), b"{ not valid json");
        assert!(LocalAssetIndex::from_root(&root, "36.json").is_none());
        assert!(LocalAssetIndex::from_root(&root, "../36.json").is_none());

        let valid_root = scratch("valid");
        let ru_hash = "6daa46d0e8f5cbaa19d34002cb291ffc48a2a220";
        let de_hash = "11223344556677889900aabbccddeeff00112233";
        let sound_hash = "abcdef0123456789abcdef0123456789abcdef01";
        let index_json = format!(
            concat!(
                "{{",
                "\"objects\": {{",
                "\"minecraft/lang/ru_ru.json\": {{\"hash\": \"{ru_hash}\", \"size\": 26}},",
                "\"minecraft/lang/de_de.json\": {{\"hash\": \"{de_hash}\", \"size\": 2}},",
                "\"minecraft/sounds.json\": {{\"hash\": \"{sound_hash}\", \"size\": 4}},",
                "\"minecraft/lang/bad/nested.json\": {{\"hash\": \"{de_hash}\", \"size\": 2}},",
                "\"../escape.txt\": {{\"hash\": \"{de_hash}\", \"size\": 2}},",
                "\"minecraft/bad_hash.txt\": {{\"hash\": \"../../outside\", \"size\": 2}}",
                "}}}}"
            ),
            ru_hash = ru_hash,
            de_hash = de_hash,
            sound_hash = sound_hash,
        );
        write_file(&valid_root.join("indexes/36.json"), index_json.as_bytes());
        write_file(
            &valid_root.join(format!("objects/{}/{ru_hash}", &ru_hash[..2])),
            br#"{"options.title":"Menu"}"#,
        );
        write_file(
            &valid_root.join(format!("objects/{}/{sound_hash}", &sound_hash[..2])),
            b"ogg!",
        );
        write_file(&valid_root.join("outside"), b"secret");

        let index = LocalAssetIndex::from_root(&valid_root, "36.json").unwrap();
        assert_eq!(
            index.read_object("minecraft/lang/ru_ru.json").as_deref(),
            Some(br#"{"options.title":"Menu"}"#.as_slice())
        );
        assert_eq!(
            index.read_object("minecraft/sounds.json").as_deref(),
            Some(b"ogg!".as_slice())
        );
        assert_eq!(index.read_object("minecraft/lang/de_de.json"), None);
        assert_eq!(index.read_object("../escape.txt"), None);
        assert_eq!(index.read_object("minecraft/lang/../../outside"), None);
        assert_eq!(index.read_object("minecraft/bad_hash.txt"), None);
        assert_eq!(index.read_object("/minecraft/sounds.json"), None);
        assert_eq!(index.read_object("minecraft\\sounds.json"), None);
        assert_eq!(
            index.language_codes(),
            vec!["de_de".to_owned(), "ru_ru".to_owned()]
        );

        let fallback_root = scratch("fallback");
        write_file(
            &fallback_root.join("indexes/29.json"),
            br#"{"objects":{"minecraft/lang/fr_fr.json":{"hash":"aabbcc"}}}"#,
        );
        write_file(
            &fallback_root.join("indexes/32.json"),
            br#"{"objects":{"minecraft/lang/ru_ru.json":{"hash":"ddeeff"}}}"#,
        );
        write_file(&fallback_root.join("indexes/40.json"), b"corrupt");
        let picked = discover_in_roots(&[fallback_root.clone()]).unwrap();
        assert_eq!(picked.language_codes(), vec!["ru_ru".to_owned()]);

        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&valid_root);
        let _ = fs::remove_dir_all(&fallback_root);
    }
}
