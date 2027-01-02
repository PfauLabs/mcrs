use mcrs_minecraft_chunk::SectionKind;
use mcrs_minecraft_chunk::section::Biomes;
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_nbt::Error as NbtError;
use mcrs_minecraft_nbt::Tag;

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
        .map(|y| section(y as i8 - 4, rng).map(Tag::Compound))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| NbtError::SerdeError("palette bit width out of range".to_string()))?;

    let mut root = Compound::new();
    root.insert("DataVersion", VERSION.world_version);
    root.insert("xPos", x);
    root.insert("zPos", z);
    root.insert("yPos", -4);
    root.insert("status", "minecraft:full".to_string());
    root.insert("sections", sections);
    root.insert("Heightmaps", heightmaps());
    root.insert("isLightOn", true);
    root.insert("block_entities", block_entities(rng));
    root.insert("InhabitedTime", 0_i64);
    root.insert("LastUpdate", 0_i64);

    let mut file = Vec::new();
    root.write_file(&mut file, "")
        .map_err(|error| NbtError::SerdeError(error.to_string()))?;
    Ok(file)
}

fn section(y: i8, rng: &mut Rng) -> Option<Compound> {
    let mut s = Compound::new();
    s.insert("Y", y);
    s.insert(
        "block_states",
        container(block_palette_len(rng), 4096, 4, block_entry, rng)?,
    );
    s.insert(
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
        s.insert("SkyLight", Tag::ByteArray(light(rng)));
        s.insert("BlockLight", Tag::ByteArray(light(rng)));
    }
    Some(s)
}

fn container(
    len: usize,
    cells: usize,
    min_bits: u32,
    entry: fn(usize) -> Tag,
    rng: &mut Rng,
) -> Option<Compound> {
    let mut c = Compound::new();
    c.insert("palette", Tag::List((0..len).map(entry).collect()));
    if len > 1 {
        let bits = mcrs_minecraft_chunk::PackedArray::bits_for(len).max(min_bits);
        let bits = mcrs_minecraft_chunk::Bits::new(bits)?;
        let indices: Vec<u16> = (0..cells).map(|_| rng.below(len) as u16).collect();
        c.insert(
            "data",
            Tag::from(
                mcrs_minecraft_chunk::PackedArray::pack_words(bits, &indices, |&i| u32::from(i))
                    .collect::<Box<[i64]>>()
                    .into_vec(),
            ),
        );
    }
    Some(c)
}

fn block_entry(index: usize) -> Tag {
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
    let mut entry = Compound::new();
    entry.insert("id", name.to_string());
    if index.is_multiple_of(3) {
        let mut props = Compound::new();
        props.insert("axis", "x".to_string());
        props.insert("waterlogged", "false".to_string());
        entry.insert("properties", props);
    }
    Tag::Compound(entry)
}

fn biome_entry(index: usize) -> Tag {
    let name = match index % 4 {
        0 => "minecraft:plains",
        1 => "minecraft:ocean",
        2 => "minecraft:forest",
        _ => "minecraft:the_void",
    };
    Tag::from(name.to_string())
}

fn light(rng: &mut Rng) -> Box<[u8]> {
    (0..LIGHT_BYTES).map(|_| rng.below(256) as u8).collect()
}

fn heightmaps() -> Compound {
    let mut maps = Compound::new();
    for name in ["WORLD_SURFACE", "MOTION_BLOCKING", "OCEAN_FLOOR"] {
        maps.insert(name, Tag::from(vec![0x0123_4567_89ab_cdef_i64; 37]));
    }
    maps
}

fn block_entities(rng: &mut Rng) -> Vec<Tag> {
    (0..rng.below(2))
        .map(|_| {
            let mut be = Compound::new();
            be.insert("id", "minecraft:chest".to_string());
            be.insert("x", rng.below(16) as i32);
            be.insert("y", rng.below(256) as i32);
            be.insert("z", rng.below(16) as i32);
            Tag::Compound(be)
        })
        .collect()
}
