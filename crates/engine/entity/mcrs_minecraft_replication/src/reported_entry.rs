use mcrs_minecraft_protocol_field::entity::MetadataEntry;

#[derive(Clone, Debug, PartialEq)]
pub struct ReportedEntry {
    pub entry: MetadataEntry<'static>,
    pub state: EntryState,
    pub restart: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryState {
    Set,
    Default,
    Removed,
}
