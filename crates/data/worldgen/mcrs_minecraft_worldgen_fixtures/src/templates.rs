use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_builtin as builtin;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::corpus_path::{corpus_path, vanilla_dir};
use crate::files_with_extension::nbt_files;

pub fn templates() -> BTreeMap<PathBuf, Vec<u8>> {
    let base = vanilla_dir().join("structure");
    let mut templates = BTreeMap::new();
    for path in nbt_files(&base) {
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let relative = path
            .strip_prefix(&base)
            .expect("the file is under the base");
        templates.insert(relative.to_owned(), bytes);
    }
    for path in builtin::template_paths("minecraft/structure") {
        let bytes = builtin::asset(&path).expect("a listed built-in template builds");
        let relative = Path::new(&path)
            .strip_prefix("minecraft/structure")
            .expect("a template path is under the structure directory");
        templates.insert(relative.to_owned(), bytes);
    }
    templates
}

pub fn template(id: &ResourceLocationBuf) -> Option<Vec<u8>> {
    let path = format!("{}/structure/{}.nbt", id.namespace(), id.path());
    builtin::asset(&path).or_else(|| std::fs::read(corpus_path(&path)).ok())
}

pub fn is_built_template(id: &ResourceLocationBuf) -> bool {
    builtin::asset(&format!("{}/structure/{}.nbt", id.namespace(), id.path())).is_some()
}
