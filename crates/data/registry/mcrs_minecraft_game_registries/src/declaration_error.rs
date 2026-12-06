use mcrs_minecraft_resource::ResourceLocationBuf;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum DeclarationError {
    #[error("the data pack report: {0}")]
    Datapack(#[source] serde_json::Error),
    #[error("the registry report: {0}")]
    Registries(#[source] serde_json::Error),
    #[error("the registry report does not list the registry {0}")]
    Unreported(ResourceLocationBuf),
    #[error("the registry report: {registry}: {name} is not a resource location")]
    InvalidName {
        registry: ResourceLocationBuf,
        name: String,
    },
    #[error(
        "the registry report: {registry}: {name}: the protocol id {protocol_id} is outside the entry count or taken"
    )]
    ProtocolId {
        registry: ResourceLocationBuf,
        name: ResourceLocationBuf,
        protocol_id: usize,
    },
}
