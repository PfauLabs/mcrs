use std::sync::LazyLock;

use mcrs_minecraft_resource_set::is_resource::is_resource;
use mcrs_minecraft_resource_set::resource_set::ResourceSet;

pub fn client_pack() -> &'static ResourceSet {
    static SET: LazyLock<ResourceSet> = LazyLock::new(|| {
        mcrs_minecraft_client_jar::resolve(is_resource)
            .unwrap()
            .into_iter()
            .collect()
    });
    &SET
}
