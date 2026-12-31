use std::cell::Cell;
use std::io::Write;
use std::path::PathBuf;

use mcrs_minecraft_anvil::{Chunk, ChunkError, PaletteLookup, Properties, parse_chunk_in_slot};
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_region_file::{
    RecordCompression, RecordPayload, RecordRead, RegionError, RegionFile, SECTOR_BYTES,
};
use mcrs_voxel::ColumnPos;

pub(crate) const GZIP: u8 = 1;
pub(crate) const ZLIB: u8 = 2;
pub(crate) const NONE: u8 = 3;
pub(crate) const LZ4: u8 = 4;
pub(crate) const EXTERNAL: u8 = 128;

pub(crate) struct Fixture {
    pub(crate) dir: PathBuf,
}

impl Fixture {
    pub(crate) fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("mcrs_anvil_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self { dir }
    }

    pub(crate) fn region(&self, x: i32, z: i32, slots: &[(i32, i32, u8, Vec<u8>)]) -> PathBuf {
        let path = self.dir.join(format!("r.{x}.{z}.mca"));
        std::fs::write(&path, build_region(slots)).unwrap();
        path
    }

    pub(crate) fn external(&self, x: i32, z: i32, bytes: &[u8]) {
        std::fs::write(self.dir.join(format!("c.{x}.{z}.mcc")), bytes).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub(crate) fn build_region(slots: &[(i32, i32, u8, Vec<u8>)]) -> Vec<u8> {
    let mut header = vec![0u8; 2 * SECTOR_BYTES];
    let mut body = Vec::new();
    for (x, z, version, payload) in slots {
        let sector = 2 + body.len() / SECTOR_BYTES;
        let mut record = Vec::with_capacity(5 + payload.len());
        record.extend_from_slice(&(payload.len() as i32 + 1).to_be_bytes());
        record.push(*version);
        record.extend_from_slice(payload);
        let sector_count = record.len().div_ceil(SECTOR_BYTES);
        record.resize(sector_count * SECTOR_BYTES, 0);
        body.extend_from_slice(&record);

        let slot = ((z & 31) * 32 + (x & 31)) as usize;
        let entry = ((sector as i32) << 8 | sector_count as i32).to_be_bytes();
        header[slot * 4..slot * 4 + 4].copy_from_slice(&entry);
        header[SECTOR_BYTES + slot * 4..SECTOR_BYTES + slot * 4 + 4]
            .copy_from_slice(&1_700_000_000i32.to_be_bytes());
    }
    header.extend_from_slice(&body);
    header
}

pub(crate) fn deflated(nbt: &[u8]) -> RecordPayload {
    RecordPayload::compress(nbt, RecordCompression::Zlib).unwrap()
}

pub(crate) fn compress(version: u8, nbt: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    match version {
        GZIP => {
            let mut w = flate2::write::GzEncoder::new(&mut out, flate2::Compression::default());
            w.write_all(nbt).unwrap();
            w.finish().unwrap();
        }
        ZLIB => {
            let mut w = flate2::write::ZlibEncoder::new(&mut out, flate2::Compression::default());
            w.write_all(nbt).unwrap();
            w.finish().unwrap();
        }
        NONE => out.extend_from_slice(nbt),
        LZ4 => {
            let mut w = lz4_java_wrc::Lz4BlockOutput::new(&mut out);
            w.write_all(nbt).unwrap();
            w.flush().unwrap();
            drop(w);
        }
        other => panic!("no encoder for compression {other}"),
    }
    out
}

pub(crate) fn nbt_bytes(compound: &NbtCompound) -> Vec<u8> {
    let mut file = mcrs_minecraft_nbt::write_adaptor::WriteAdaptor::new(vec![10, 0, 0]);
    compound.serialize_content(&mut file).unwrap();
    file.into_inner()
}

pub(crate) fn block(name: &str) -> NbtCompound {
    let mut entry = NbtCompound::new();
    entry.put_string("id", name.to_string());
    entry
}

pub(crate) fn block_with(name: &str, key: &str, value: &str) -> NbtCompound {
    let mut props = NbtCompound::new();
    props.put_string(key, value.to_string());
    let mut entry = block(name);
    entry.put_component("properties", props);
    entry
}

pub(crate) fn container(palette: Vec<NbtTag>, data: Option<Vec<i64>>) -> NbtCompound {
    let mut c = NbtCompound::new();
    c.put_list("palette", palette);
    if let Some(data) = data {
        c.put("data", NbtTag::LongArray(data));
    }
    c
}

pub(crate) fn pack(entries: &[u16], bits: u32) -> Vec<i64> {
    let per_long = 64 / bits as usize;
    let mut longs = vec![0i64; entries.len().div_ceil(per_long)];
    for (index, &entry) in entries.iter().enumerate() {
        let shift = (index % per_long) as u32 * bits;
        longs[index / per_long] |= (u64::from(entry) << shift) as i64;
    }
    longs
}

pub(crate) fn section(y: i8, block_states: NbtCompound) -> NbtCompound {
    let mut s = NbtCompound::new();
    s.put_byte("Y", y);
    s.put_component("block_states", block_states);
    s
}

pub(crate) fn chunk_nbt(x: i32, z: i32, sections: Vec<NbtTag>) -> NbtCompound {
    chunk_nbt_versioned(x, z, sections, VERSION.world_version)
}

pub(crate) fn chunk_nbt_versioned(
    x: i32,
    z: i32,
    sections: Vec<NbtTag>,
    data_version: i32,
) -> NbtCompound {
    let mut root = chunk_nbt_without_status(x, z, sections, data_version);
    root.put_string("status", "minecraft:full".to_string());
    root
}

pub(crate) fn chunk_nbt_without_status(
    x: i32,
    z: i32,
    sections: Vec<NbtTag>,
    data_version: i32,
) -> NbtCompound {
    let mut root = NbtCompound::new();
    root.put_int("DataVersion", data_version);
    root.put_int("xPos", x);
    root.put_int("zPos", z);
    root.put_int("yPos", -4);
    root.put_bool("isLightOn", true);
    root.put_long("InhabitedTime", 42);
    root.put_long("LastUpdate", 1757);
    root.put_list("sections", sections);
    root
}

pub(crate) fn retrogen_record(target_status: &str, rerun: &[&str]) -> NbtCompound {
    let mut record = NbtCompound::new();
    record.put_string("target_status", target_status.to_string());
    record.put_list(
        "statuses_to_rerun",
        rerun
            .iter()
            .map(|status| NbtTag::String(status.to_string()))
            .collect(),
    );
    record
}

pub(crate) fn chunk_with_retrogen(status: &str, record: NbtCompound) -> NbtCompound {
    let mut root = chunk_nbt_without_status(0, 0, Vec::new(), VERSION.world_version);
    root.put_string("status", status.to_string());
    root.put_component("retrogen", record);
    root
}

pub(crate) fn quart_biomes(entries: &[u16]) -> NbtCompound {
    container(
        vec![
            NbtTag::String("minecraft:plains".to_string()),
            NbtTag::String("minecraft:desert".to_string()),
        ],
        Some(pack(entries, 1)),
    )
}

pub(crate) fn section_with_noise_biomes(y: i8, noise_biomes: NbtCompound) -> NbtCompound {
    let mut s = section(
        y,
        container(vec![NbtTag::Compound(block("minecraft:stone"))], None),
    );
    s.put_component("noise_biomes", noise_biomes);
    s
}

pub(crate) fn chunk_at(status: &str, sections: Vec<NbtTag>) -> NbtCompound {
    let mut root = chunk_nbt_without_status(0, 0, sections, VERSION.world_version);
    root.put_string("status", status.to_string());
    root
}

pub(crate) fn single_slot(version: u8, root: &NbtCompound) -> Vec<(i32, i32, u8, Vec<u8>)> {
    vec![(0, 0, version, compress(version, &nbt_bytes(root)))]
}

#[derive(Default)]
pub(crate) struct TestRegistry {
    pub(crate) asked: Cell<usize>,
}

pub(crate) const AIR: VoxelId = VoxelId(0);
pub(crate) const STONE: VoxelId = VoxelId(100);
pub(crate) const OAK_LOG: VoxelId = VoxelId(200);
pub(crate) const OAK_LOG_Y: VoxelId = VoxelId(201);
pub(crate) const BEDROCK: VoxelId = VoxelId(300);
pub(crate) const DEEPSLATE: VoxelId = VoxelId(301);
pub(crate) const PLAINS: u8 = 1;
pub(crate) const DESERT: u8 = 2;

pub(crate) fn numbered(index: u16) -> VoxelId {
    VoxelId(1000 + index)
}

impl PaletteLookup<VoxelId> for &TestRegistry {
    fn resolve(&mut self, name: &str, properties: Properties<'_>) -> Option<VoxelId> {
        self.asked.set(self.asked.get() + 1);
        match name {
            "minecraft:air" => Some(AIR),
            "minecraft:stone" => Some(STONE),
            "minecraft:oak_log" if properties.get("axis") == Some("y") => Some(OAK_LOG_Y),
            "minecraft:oak_log" => Some(OAK_LOG),
            "minecraft:bedrock" => Some(BEDROCK),
            "minecraft:deepslate" => Some(DEEPSLATE),
            _ => name
                .strip_prefix("minecraft:block_")?
                .parse()
                .ok()
                .map(numbered),
        }
    }
}

impl PaletteLookup<u8> for &TestRegistry {
    fn resolve(&mut self, name: &str, _properties: Properties<'_>) -> Option<u8> {
        match name {
            "minecraft:plains" => Some(PLAINS),
            "minecraft:desert" => Some(DESERT),
            _ => None,
        }
    }
}

pub(crate) fn read_one(
    fixture: &Fixture,
    version: u8,
    root: &NbtCompound,
) -> Result<Chunk, RegionError<ChunkError>> {
    read_with(fixture, version, root, &TestRegistry::default())
}

pub(crate) fn read_with(
    fixture: &Fixture,
    version: u8,
    root: &NbtCompound,
    registry: &TestRegistry,
) -> Result<Chunk, RegionError<ChunkError>> {
    let path = fixture.region(0, 0, &single_slot(version, root));
    Ok(read_region_record(
        &RegionFile::open(&path).unwrap(),
        ColumnPos::new(0, 0),
        chunk_parser(ColumnPos::new(0, 0), registry),
    )?
    .unwrap()
    .value)
}

pub(crate) fn chunk_parser(
    slot: ColumnPos,
    registry: &TestRegistry,
) -> impl Fn(&[u8]) -> Result<Option<Chunk>, ChunkError> + '_ {
    move |nbt| {
        let (mut blocks, mut biomes) = (registry, registry);
        parse_chunk_in_slot(slot, nbt, &mut blocks, &mut biomes, |_| true)
    }
}

pub(crate) fn read_region_record<T>(
    region: &RegionFile,
    pos: ColumnPos,
    parse: impl Fn(&[u8]) -> Result<Option<T>, ChunkError>,
) -> Result<Option<RecordRead<T>>, RegionError<ChunkError>> {
    let stored = region.stored_record(pos).map_err(|error| RegionError {
        path: error.path,
        kind: error.kind.widen(),
    })?;
    stored.map_or(Ok(None), |stored| stored.decode(parse))
}
