#[derive(Debug, thiserror::Error)]
pub enum ChunkError {
    #[error("{0}")]
    Nbt(#[from] mcrs_minecraft_nbt::Error),
    #[error("{0}")]
    NbtWrite(#[from] mcrs_minecraft_nbt_serde::SerializeError),
    #[error("DataVersion {found}, expected {expected}")]
    DataVersion { found: i32, expected: i32 },
    #[error("no DataVersion, expected {expected}")]
    MissingDataVersion { expected: i32 },
    #[error("the chunk has no status")]
    MissingStatus,
    #[error("the record in slot {slot_x},{slot_z} says it is chunk {x},{z}")]
    WrongPosition {
        slot_x: i32,
        slot_z: i32,
        x: i32,
        z: i32,
    },
    #[error("`{name}` is not a block state this registry knows")]
    UnknownPaletteEntry { name: String },
    #[error("section {y}: `{field}` palette is empty")]
    EmptyPalette { y: i8, field: &'static str },
    #[error(
        "section {y}: `{field}` palette has {len} entries, more than the {max} an index can address"
    )]
    PaletteTooLarge {
        y: i8,
        field: &'static str,
        len: usize,
        max: usize,
    },
    #[error("section {y}: `{field}` needs {bits} bits per entry but has no `data`")]
    MissingData {
        y: i8,
        field: &'static str,
        bits: u32,
    },
    #[error("section {y}: `{field}` has {bits} bits per entry, more than an index can address")]
    PaletteWidth {
        y: i8,
        field: &'static str,
        bits: u32,
    },
    #[error("section {y}: `{field}` has a single-entry palette but also carries `data`")]
    UnexpectedData { y: i8, field: &'static str },
    #[error(
        "section {y}: `{field}` `data` is {found} longs, expected {expected} at {bits} bits per entry"
    )]
    DataLength {
        y: i8,
        field: &'static str,
        found: usize,
        expected: usize,
        bits: u32,
    },
    #[error("section {y}: `{field}` entry {index} is out of range for a palette of {len}")]
    PaletteIndex {
        y: i8,
        field: &'static str,
        index: u16,
        len: usize,
    },
    #[error("section {y}: `{field}` is {found} bytes, expected 2048")]
    LightLength {
        y: i8,
        field: &'static str,
        found: usize,
    },
    #[error("block {x},{y},{z} is not in chunk {chunk_x},{chunk_z}")]
    BlockOutsideChunk {
        x: i32,
        y: i32,
        z: i32,
        chunk_x: i32,
        chunk_z: i32,
    },
    #[error("chunk {x},{z} holds no block states for section {section_y}")]
    NoBlockStates { x: i32, z: i32, section_y: i32 },
    #[error("section {y}: `{field}` holds id {id}, which the palette names never handed out")]
    UnnamedPaletteId { y: i8, field: &'static str, id: u16 },
}
