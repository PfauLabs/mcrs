use mcrs_minecraft_chunk::SectionKind;
use mcrs_minecraft_chunk::section::Biomes;
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_nbt::Error as NbtError;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;

use mcrs_minecraft_anvil::LIGHT_BYTES;

pub(crate) const CHUNKS: usize = 1024;
pub(crate) const SECTIONS_PER_CHUNK: usize = 24;

pub(crate) fn region_chunks() -> impl Iterator<Item = Result<Vec<u8>, NbtError>> {
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    (0..CHUNKS).map(move |i| chunk(i as i32 % 32, i as i32 / 32, &mut rng))
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }

    fn percent(&mut self, chance: usize) -> bool {
        self.below(100) < chance
    }
}

fn block_palette_len(rng: &mut Rng) -> usize {
    match rng.below(1000) {
        0..=619 => 1,
        620..=626 => 3,
        627..=976 => 5 + rng.below(12),
        977..=996 => 17 + rng.below(16),
        _ => 33 + rng.below(32),
    }
}

fn chunk(x: i32, z: i32, rng: &mut Rng) -> Result<Vec<u8>, NbtError> {
    let sections = (0..SECTIONS_PER_CHUNK)
        .map(|y| section(y as i8 - 4, rng).map(NbtTag::Compound))
        .collect::<Option<_>>()
        .ok_or_else(|| NbtError::SerdeError("palette bit width out of range".to_string()))?;

    let mut root = NbtCompound::new();
    root.put_int("DataVersion", VERSION.world_version);
    root.put_int("xPos", x);
    root.put_int("zPos", z);
    root.put_int("yPos", -4);
    root.put_string("status", "minecraft:full".to_string());
    root.put_list("sections", sections);
    root.put_component("Heightmaps", heightmaps());
    root.put_bool("isLightOn", true);
    root.put_list("block_entities", block_entities(rng));
    root.put_long("InhabitedTime", 0);
    root.put_long("LastUpdate", 0);

    let mut file = mcrs_minecraft_nbt::write_adaptor::WriteAdaptor::new(vec![10, 0, 0]);
    root.serialize_content(&mut file)?;
    Ok(file.into_inner())
}

fn section(y: i8, rng: &mut Rng) -> Option<NbtCompound> {
    let mut s = NbtCompound::new();
    s.put_byte("Y", y);
    s.put_component(
        "block_states",
        container(block_palette_len(rng), 4096, 4, block_entry, rng)?,
    );
    s.put_component(
        "biomes",
        container(
            if rng.percent(78) { 1 } else { 2 + rng.below(3) },
            Biomes::ENTRY_COUNT,
            1,
            biome_entry,
            rng,
        )?,
    );
    if rng.percent(13) {
        s.put("SkyLight", NbtTag::ByteArray(light(rng)));
        s.put("BlockLight", NbtTag::ByteArray(light(rng)));
    }
    Some(s)
}

fn container(
    len: usize,
    cells: usize,
    min_bits: u32,
    entry: fn(usize) -> NbtTag,
    rng: &mut Rng,
) -> Option<NbtCompound> {
    let mut c = NbtCompound::new();
    c.put_list("palette", (0..len).map(entry).collect());
    if len > 1 {
        let bits = mcrs_minecraft_chunk::PackedArray::bits_for(len).max(min_bits);
        let bits = mcrs_minecraft_chunk::Bits::new(bits)?;
        let indices: Vec<u16> = (0..cells).map(|_| rng.below(len) as u16).collect();
        c.put(
            "data",
            NbtTag::LongArray(
                mcrs_minecraft_chunk::PackedArray::pack_from(bits, &indices, |&i| u32::from(i))
                    .into_vec(),
            ),
        );
    }
    Some(c)
}

fn block_entry(index: usize) -> NbtTag {
    let name = match index % 8 {
        0 => "minecraft:air",
        1 => "minecraft:stone",
        2 => "minecraft:deepslate",
        3 => "minecraft:water",
        4 => "minecraft:dirt",
        5 => "minecraft:grass_block",
        6 => "minecraft:oak_log",
        _ => "minecraft:andesite",
    };
    let mut entry = NbtCompound::new();
    entry.put_string("id", name.to_string());
    if index.is_multiple_of(3) {
        let mut props = NbtCompound::new();
        props.put_string("axis", "x".to_string());
        props.put_string("waterlogged", "false".to_string());
        entry.put_component("properties", props);
    }
    NbtTag::Compound(entry)
}

fn biome_entry(index: usize) -> NbtTag {
    let name = match index % 4 {
        0 => "minecraft:plains",
        1 => "minecraft:ocean",
        2 => "minecraft:forest",
        _ => "minecraft:the_void",
    };
    NbtTag::String(name.to_string())
}

fn light(rng: &mut Rng) -> Box<[u8]> {
    (0..LIGHT_BYTES).map(|_| rng.below(256) as u8).collect()
}

fn heightmaps() -> NbtCompound {
    let mut maps = NbtCompound::new();
    for name in ["WORLD_SURFACE", "MOTION_BLOCKING", "OCEAN_FLOOR"] {
        maps.put(name, NbtTag::LongArray(vec![0x0123_4567_89ab_cdef; 37]));
    }
    maps
}

fn block_entities(rng: &mut Rng) -> Vec<NbtTag> {
    (0..rng.below(2))
        .map(|_| {
            let mut be = NbtCompound::new();
            be.put_string("id", "minecraft:chest".to_string());
            be.put_int("x", rng.below(16) as i32);
            be.put_int("y", rng.below(256) as i32);
            be.put_int("z", rng.below(16) as i32);
            NbtTag::Compound(be)
        })
        .collect()
}
