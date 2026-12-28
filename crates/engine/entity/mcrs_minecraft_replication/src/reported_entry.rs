use mcrs_minecraft_protocol_field::entity::MetadataEntry;

#[derive(Clone, Debug, PartialEq)]
pub struct ReportedEntry {
    pub entry: MetadataEntry<'static>,
    pub restart: bool,
    pub at_default: bool,
}
