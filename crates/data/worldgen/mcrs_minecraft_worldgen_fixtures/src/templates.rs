use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_builtin as builtin;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::corpus_path::{corpus_file, vanilla_file, vanilla_files};

pub fn templates() -> BTreeMap<PathBuf, Vec<u8>> {
    let mut templates = BTreeMap::new();
    for path in vanilla_files("structure", ".nbt") {
        let relative = Path::new(&path)
            .strip_prefix("structure")
            .expect("the file is under the base");
        templates.insert(relative.to_owned(), vanilla_file(&path));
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
    builtin::asset(&path).or_else(|| corpus_file(&path))
}

pub fn is_built_template(id: &ResourceLocationBuf) -> bool {
    builtin::asset(&format!("{}/structure/{}.nbt", id.namespace(), id.path())).is_some()
}
