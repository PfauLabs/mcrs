use std::path::Path;

use bevy::asset::io::memory::Dir;
use mcrs_minecraft_client_jar::Files;

pub fn fill(root: &Dir, files: Files) {
    for (path, bytes) in files {
        root.insert_asset(&Path::new("assets").join(path), bytes);
    }
}

#[cfg(any(test, feature = "test-support"))]
#[expect(
    clippy::unwrap_used,
    reason = "a test fixture with no caller to report to"
)]
pub fn resource_files() -> &'static Files {
    static FILES: std::sync::LazyLock<Files> = std::sync::LazyLock::new(|| {
        let mut files =
            mcrs_minecraft_client_jar::resolve(mcrs_minecraft_client_jar::is_resource).unwrap();
        for group in mcrs_minecraft_client_jar::PinnedGroup::ALL {
            let layer =
                mcrs_minecraft_client_jar::pinned_assets(group, mcrs_minecraft_client_jar::OBJECTS);
            assert!(layer.failures.is_empty(), "{:?}", layer.failures);
            let layer = layer.files;
            files.retain(|(name, _)| layer.iter().all(|(above, _)| above != name));
            files.extend(layer);
        }
        files
    });
    &FILES
}
