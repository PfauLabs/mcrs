use std::path::Path;

use bevy::asset::io::memory::Dir;
use mcrs_zip::Files;

pub fn fill(root: &Dir, files: Files) {
    for (path, bytes) in files {
        root.insert_asset(&Path::new("assets").join(path), bytes);
    }
}
