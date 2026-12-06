use mcrs_minecraft_resource::ResourceLocationBuf;

#[must_use]
pub fn entry_path(registry: &str, name: &ResourceLocationBuf) -> String {
    format!("data/{}/{registry}/{}.json", name.namespace(), name.path())
}
