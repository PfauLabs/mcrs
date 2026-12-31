use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_volume::ColumnLayout;
use std::collections::HashMap;
use std::sync::LazyLock;

use bytes::Buf;
use glam::IVec3;
use mcrs_minecraft_block_entity::TypedBlockEntity;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_fixtures::fixture;
use mcrs_minecraft_nbt::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt_serde::to_nbt_compound;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_random::xoroshiro::XoroshiroRandom;
use mcrs_minecraft_structure_piece::piece::LiquidSettings;
use mcrs_minecraft_value_provider::HeightContext;
use mcrs_minecraft_volume::{BoxVolume, Volume};
use mcrs_minecraft_worldgen_feature::placer::{BiomeMask, BoxRegion, WorldStates};
use mcrs_minecraft_worldgen_fixtures::dump_string;
use mcrs_minecraft_worldgen_structure::frozen::{FrozenStructures, StructureKind};
use mcrs_minecraft_worldgen_structure::orient::world_pos;
use mcrs_minecraft_worldgen_structure::piece::{Piece, Start};
use mcrs_minecraft_worldgen_structure::plan::{layout, site};
use mcrs_minecraft_worldgen_structure::site::{BaseColumn, Context, SiteWorld};
use mcrs_minecraft_worldgen_structure::spawn_condition::{SpawnContext, VariantTables};
use mcrs_minecraft_worldgen_template_place::{
    GeneratedEntity, allays, cat, drowned, elder_guardian, evoker, vindicator, witch,
};
use mcrs_voxel::{BlockPos, BoundingBox, ColumnPos};

use crate::fault::{Checked, Fault, OrFault};

use super::structure_pieces::read_box;
use super::structure_pieces::read_nbt;
use super::template_parity::canonical;
use super::template_parity::fnv;
use super::template_parity::program;
use super::template_parity::state_named;
use super::template_parity::written;
use mcrs_minecraft_biome::biome_climate::{BiomeClimate, RAIN_TEMPERATURE, temperature};
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_heightmap::{HeightmapPredicates, heightmap_predicates};
use mcrs_minecraft_registry_fixtures::block_tags;
use mcrs_minecraft_registry_fixtures::blocks;
use mcrs_minecraft_registry_fixtures::corpus;
use mcrs_minecraft_registry_fixtures::corpus_climate;
use mcrs_minecraft_registry_fixtures::corpus_state_of;
use mcrs_minecraft_worldgen_feature::placer::FeatureBuffers;
use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, Site};
use mcrs_minecraft_worldgen_generator::feature_program::FeatureProgram;
use mcrs_minecraft_worldgen_generator::structure_place::{column_clip, place_start};
use mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::world_states;
use mcrs_minecraft_worldgen_generator_fixtures::structures::frozen_shared;
use mcrs_minecraft_worldgen_generator_fixtures::structures::parse_state;
use mcrs_minecraft_worldgen_generator_fixtures::structures::resolve;
use mcrs_minecraft_worldgen_seed_map::heightmap_kind;

const MAGIC: &[u8; 8] = b"MCSTRGE0";

struct DumpEntity {
    type_id: String,
    nbt: NbtCompound,
}

struct DumpChunk {
    chunk: ColumnPos,
    stream_seed: i64,
    count: u32,
    hash: u64,
    full: Option<Vec<([i32; 3], u32)>>,
    block_entities: Vec<([i32; 3], String, NbtCompound)>,
    entities: Vec<DumpEntity>,
    rng: [i64; 2],
}

struct DumpStart {
    bounds: BoundingBox,
    pieces: u32,
    step: u8,
    index: u32,
    chunks: Vec<DumpChunk>,
}

struct DumpCase {
    structure: String,
    dimension: String,
    biome: String,
    base: u8,
    seed: i64,
    chunk: ColumnPos,
    start: Option<DumpStart>,
}

struct Dump {
    palette: Vec<String>,
    cases: Vec<DumpCase>,
}

fn vec3(r: &mut bytes::Bytes) -> [i32; 3] {
    [r.get_i32_le(), r.get_i32_le(), r.get_i32_le()]
}

fn read_chunk(r: &mut bytes::Bytes, structure: &str) -> Checked<DumpChunk> {
    let chunk = ColumnPos::new(r.get_i32_le(), r.get_i32_le());
    let stream_seed = r.get_i64_le();
    let count = r.get_u32_le();
    let hash = r.get_u64_le();
    let full = (r.get_u8() == 1).then(|| {
        (0..count)
            .map(|_| {
                let pos = vec3(r);
                (pos, r.get_u32_le())
            })
            .collect()
    });
    let mut block_entities = Vec::new();
    for _ in 0..r.get_u32_le() {
        let pos = vec3(r);
        let type_id = dump_string(r);
        let nbt = read_nbt(r, &format!("{structure} {type_id} at {pos:?}"))?;
        block_entities.push((pos, type_id, nbt));
    }
    let mut entities = Vec::new();
    for _ in 0..r.get_u32_le() {
        let type_id = dump_string(r);
        let nbt = read_nbt(r, &format!("{structure} {type_id}"))?;
        let len = r.get_u32_le() as usize;
        r.advance(len);
        entities.push(DumpEntity { type_id, nbt });
    }
    let rng = [r.get_i64_le(), r.get_i64_le()];
    Ok(DumpChunk {
        chunk,
        stream_seed,
        count,
        hash,
        full,
        block_entities,
        entities,
        rng,
    })
}

fn read_start(r: &mut bytes::Bytes, structure: &str) -> Checked<DumpStart> {
    let bounds = read_box(r);
    let pieces = r.get_u32_le();
    let step = r.get_u8();
    let index = r.get_u32_le();
    let mut chunks = Vec::new();
    for _ in 0..r.get_u32_le() {
        chunks.push(read_chunk(r, structure)?);
    }
    Ok(DumpStart {
        bounds,
        pieces,
        step,
        index,
        chunks,
    })
}

fn read_dump() -> Checked<Dump> {
    let source = fixture("structure_geometry");
    let mut r = bytes::Bytes::from(source.dump(MAGIC));
    let palette = (0..r.get_u32_le()).map(|_| dump_string(&mut r)).collect();
    let mut cases = Vec::new();
    for _ in 0..r.get_u32_le() {
        let structure = dump_string(&mut r);
        let dimension = dump_string(&mut r);
        let biome = dump_string(&mut r);
        let base = r.get_u8();
        let seed = r.get_i64_le();
        let chunk = ColumnPos::new(r.get_i32_le(), r.get_i32_le());
        let start = if r.get_u8() == 1 {
            Some(read_start(&mut r, &structure)?)
        } else {
            None
        };
        cases.push(DumpCase {
            structure,
            dimension,
            biome,
            base,
            seed,
            chunk,
            start,
        });
    }
    assert!(!r.has_remaining(), "trailing bytes in {}", source.name());
    Ok(Dump { palette, cases })
}

fn dump() -> Checked<&'static Dump> {
    static DUMP: LazyLock<Checked<Dump>> = LazyLock::new(read_dump);
    DUMP.as_ref()
        .map_err(|fault| Fault::new(format!("{fault:?}")))
}

fn predicates() -> Checked<&'static HeightmapPredicates> {
    static PREDICATES: LazyLock<Option<HeightmapPredicates>> =
        LazyLock::new(|| Some(heightmap_predicates(blocks(), block_tags()?)));
    PREDICATES.as_ref().or_fault("the corpus holds block tags")
}

fn dimension(id: &str) -> Checked<(i32, i32, i32)> {
    match id {
        "minecraft:overworld" => Ok((-64, 384, 63)),
        "minecraft:the_nether" => Ok((0, 256, 32)),
        "minecraft:the_end" => Ok((0, 256, 0)),
        other => Err(Fault::new(format!(
            "the dump names an unexpected dimension {other}"
        ))),
    }
}

fn layers(base: u8, min_y: i32) -> Checked<Vec<Option<VoxelId>>> {
    let state = |block: &str| -> Checked<VoxelId> {
        let default = corpus()
            .default_state(block)
            .or_fault(format!("the corpus holds {block}"))?;
        Ok(VoxelId::from(default.number()))
    };
    let stone = state("minecraft:stone")?;
    (min_y..=63)
        .map(|y| match base {
            0 => Ok(Some(match y {
                ..=60 => stone,
                61..=62 => state("minecraft:dirt")?,
                _ => state("minecraft:grass_block")?,
            })),
            1 => Ok(match y {
                ..=30 => Some(stone),
                31..=40 => Some(state("minecraft:gravel")?),
                41..=62 => Some(state("minecraft:water")?),
                _ => None,
            }),
            2 => Ok((!(33..=40).contains(&y)).then_some(stone)),
            other => Err(Fault::new(format!("unknown base {other}"))),
        })
        .collect()
}

struct FlatSiteWorld<'a> {
    min_y: i32,
    max_y: i32,
    layers: Vec<VoxelId>,
    biome: u8,
    climate: &'a BiomeClimate,
    states: &'a WorldStates,
    predicates: &'a HeightmapPredicates,
}

impl FlatSiteWorld<'_> {
    fn free_height(&self, heightmap: HeightmapName) -> i32 {
        let count = self
            .layers
            .len()
            .min(usize::try_from(self.max_y - self.min_y + 1).unwrap_or(0));
        self.layers
            .iter()
            .enumerate()
            .take(count)
            .rev()
            .find(|(_, state)| self.opaque(**state, heightmap))
            .map_or(self.min_y, |(layer, _)| self.min_y + layer as i32 + 1)
    }
}

impl SiteWorld for FlatSiteWorld<'_> {
    fn biome_at(&mut self, _: IVec3) -> u8 {
        self.biome
    }

    fn column_admits(&mut self, _: i32, _: i32, _: i32, _: i32, biomes: &BiomeMask) -> bool {
        biomes.contains(usize::from(self.biome))
    }

    fn all_biomes_within(&mut self, _: IVec3, _: i32, biomes: &BiomeMask) -> bool {
        biomes.contains(usize::from(self.biome))
    }

    fn free_height(&mut self, _: i32, _: i32, heightmap: HeightmapName) -> i32 {
        FlatSiteWorld::free_height(self, heightmap)
    }

    fn base_column(&mut self, _: i32, _: i32) -> BaseColumn<'_> {
        BaseColumn {
            min_y: self.min_y,
            states: &self.layers,
            air: self.states.air,
        }
    }

    fn opaque(&self, state: VoxelId, heightmap: HeightmapName) -> bool {
        self.predicates
            .get(state)
            .contains(heightmap_kind(heightmap))
    }

    fn states(&self) -> &WorldStates {
        self.states
    }

    fn cold_enough_to_snow(&mut self, pos: IVec3, sea_level: i32) -> bool {
        temperature(self.climate, pos.into(), sea_level) < RAIN_TEMPERATURE
    }
}

fn flat_start(frozen: &FrozenStructures, case: &DumpCase) -> Checked<Option<Start>> {
    let (min_y, height, sea_level) = dimension(&case.dimension)?;
    let id = *frozen
        .structure_ids
        .get(&ResourceLocationBuf::read(&case.structure)?)
        .or_fault(format!("{} is a frozen structure", case.structure))?;
    let biome = u8::try_from(
        mcrs_minecraft_registry_fixtures::biome_id(
            mcrs_minecraft_registry_fixtures::test_registries(),
            &case.biome,
        )?
        .number(),
    )?;
    let climate = corpus_climate()
        .and_then(|climate| climate.get(usize::from(biome)))
        .or_fault(format!("the corpus has the climate of {}", case.biome))?;
    let states = mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::world_states();
    let mut world = FlatSiteWorld {
        min_y,
        max_y: min_y + height - 1,
        layers: layers(case.base, min_y)?
            .into_iter()
            .map(|state| state.unwrap_or(states.air))
            .collect(),
        biome,
        climate,
        states,
        predicates: predicates()?,
    };
    let mut ctx = Context {
        frozen,
        structure: frozen
            .structures
            .get(id.0 as usize)
            .or_fault(format!("{} has a structure", case.structure))?,
        chunk: case.chunk,
        seed: case.seed,
        height: HeightContext {
            min_y,
            depth: height,
            sea_level,
        },
        accessor_min_y: min_y,
        accessor_height: height,
        world: &mut world,
    };
    let Some(site) = site(&mut ctx).filter(|site| site.biome_ok) else {
        return Ok(None);
    };
    let pieces = layout(&mut ctx, site);
    Ok(Start::new(frozen, id, pieces))
}

fn region(case: &DumpCase, bounds: BoundingBox) -> Checked<BoxRegion> {
    let (min_y, height, sea_level) = dimension(&case.dimension)?;
    let world = WorldStates::clone(
        mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::world_states(),
    );
    let air = world.air;
    let layers = layers(case.base, min_y)?;
    let mut region = BoxRegion::new(
        BlockPos::new(bounds.min.x - 16, min_y, bounds.min.z - 16),
        BlockPos::new(bounds.max.x + 16, min_y + height - 1, bounds.max.z + 16),
        air,
    );
    for (layer, state) in layers.iter().enumerate() {
        if let Some(state) = state {
            region.blocks.fill_layer(
                min_y + layer as i32,
                corpus_state_of(*state).or_fault("a layer state is a corpus state")?,
            );
        }
    }
    region.world = world;
    region.extent.sea_level = sea_level;
    region.biome = u8::try_from(
        mcrs_minecraft_registry_fixtures::biome_id(
            mcrs_minecraft_registry_fixtures::test_registries(),
            &case.biome,
        )?
        .number(),
    )?;
    let predicates = predicates()?.clone();
    Ok(
        region.with_height(move |blocks: &BoxVolume, kind: HeightmapName, _, _| {
            let max_y = blocks.bounds().max.y;
            let count = layers
                .len()
                .min(usize::try_from(max_y - min_y + 1).unwrap_or(0));
            layers
                .iter()
                .enumerate()
                .take(count)
                .rev()
                .find(|(_, state)| {
                    state.is_some_and(|state| predicates.get(state).contains(heightmap_kind(kind)))
                })
                .map_or(min_y, |(layer, _)| min_y + layer as i32 + 1)
        }),
    )
}

fn palette_index() -> Checked<&'static HashMap<VoxelId, u32>> {
    static INDEX: LazyLock<Option<HashMap<VoxelId, u32>>> = LazyLock::new(|| {
        let dump = dump().ok()?;
        Some(
            dump.palette
                .iter()
                .enumerate()
                .map(|(index, text)| (resolve(&parse_state(text)), index as u32))
                .collect(),
        )
    });
    INDEX.as_ref().or_fault("the dump reads")
}

fn palette_name(index: u32) -> &'static str {
    dump()
        .ok()
        .and_then(|dump| dump.palette.get(index as usize))
        .map_or("an unknown state", String::as_str)
}

fn by_position(entities: &[TypedBlockEntity]) -> Vec<TypedBlockEntity> {
    let mut settled: Vec<TypedBlockEntity> = Vec::new();
    for entity in entities {
        match settled
            .iter_mut()
            .find(|held| held.position() == entity.position())
        {
            Some(held) => *held = entity.clone(),
            None => settled.push(entity.clone()),
        }
    }
    settled
}

fn arrivals(entity: &GeneratedEntity, out: &mut Vec<NbtCompound>) -> Checked {
    let mut compound = to_nbt_compound(entity)?;
    let shulker = compound.get_string("id") == Some("minecraft:shulker");
    compound.child_tags.retain(|(key, _)| {
        !matches!(key.as_str(), "UUID" | "Passengers") && !(shulker && key == "Rotation")
    });
    out.push(compound);
    for passenger in &entity.passengers {
        arrivals(passenger, out)?;
    }
    Ok(())
}

fn projected(expected: &NbtCompound, ours: &NbtCompound) -> NbtCompound {
    let mut out = NbtCompound::new();
    for (key, _) in &ours.child_tags {
        if let Some(value) = expected.node(key) {
            out.child_tags.push((key.clone(), value.clone()));
        }
    }
    canonical(&out)
}

fn jigsaw_the_oracle_keeps_after_its_block_is_gone(
    pos: [i32; 3],
    type_id: &str,
    written: &[(BlockPos, VoxelId)],
) -> bool {
    type_id == BlockEntityType::Jigsaw.as_static_str()
        && written.iter().any(|(at, state)| {
            at.to_array() == pos && world_states().block_entity_of(*state).is_none()
        })
}

fn block_entity_fault(
    label: &str,
    expected: &DumpChunk,
    written: &[(BlockPos, VoxelId)],
    block_entities: &[TypedBlockEntity],
) -> Option<String> {
    let wanted: Vec<_> = expected
        .block_entities
        .iter()
        .filter(|(pos, type_id, _)| {
            !jigsaw_the_oracle_keeps_after_its_block_is_gone(*pos, type_id, written)
        })
        .collect();
    let mut ours: Vec<_> = block_entities.iter().collect();
    ours.sort_by_key(|entity| entity.position().to_array());
    if ours.len() != wanted.len() {
        return Some(format!(
            "block entities: want {} ({}), got {}",
            wanted.len(),
            wanted
                .iter()
                .map(|(pos, type_id, _)| format!("{type_id} at {pos:?}"))
                .collect::<Vec<_>>()
                .join(", "),
            ours.len()
        ));
    }
    for ((pos, type_id, want), mine) in wanted.into_iter().zip(&ours) {
        let got = match to_nbt_compound(mine) {
            Ok(got) => got,
            Err(error) => {
                return Some(format!(
                    "block entity of {label} does not serialise: {error}"
                ));
            }
        };
        if got.get_string("id") != Some(type_id.as_str()) || mine.position().to_array() != *pos {
            return Some(format!(
                "block entity: want {type_id} at {pos:?}, got {:?} at {:?}",
                got.get_string("id"),
                mine.position().to_array()
            ));
        }
        let (want, got) = (canonical(want), canonical(&got));
        if want != got {
            return Some(format!(
                "block entity {type_id} at {pos:?}:\n  want {want:?}\n  got  {got:?}"
            ));
        }
    }
    None
}

fn keys_the_level_generator_draws(id: &str) -> &'static [&'static str] {
    match id {
        "minecraft:shulker" => &[],
        "minecraft:cat" => &["LeftHanded", "sound_variant"],
        "minecraft:drowned" => &["LeftHanded", "IsBaby", "equipment"],
        _ => &["LeftHanded"],
    }
}

fn defined_by_the_game(entities: Vec<(String, NbtCompound)>) -> Vec<(String, NbtCompound)> {
    let mut kept: Vec<(String, NbtCompound)> = Vec::new();
    for (id, mut nbt) in entities {
        if matches!(
            id.as_str(),
            "minecraft:chicken" | "minecraft:zombie_nautilus"
        ) {
            continue;
        }
        let drawn = keys_the_level_generator_draws(&id);
        nbt.child_tags
            .retain(|(key, _)| key != "id" && !drawn.contains(&key.as_str()));
        let same_group = id == "minecraft:allay"
            && kept
                .last()
                .is_some_and(|(last, held)| *last == id && held.node("Pos") == nbt.node("Pos"));
        if !same_group {
            kept.push((id, nbt));
        }
    }
    kept
}

fn oversized_allay_group(entities: &[(String, NbtCompound)]) -> Option<String> {
    entities
        .chunk_by(|(last, held), (id, nbt)| last == id && held.node("Pos") == nbt.node("Pos"))
        .filter_map(|group| Some((group.first()?, group.len())))
        .find(|((id, _), size)| id == "minecraft:allay" && !(1..=3).contains(size))
        .map(|((_, nbt), size)| format!("a group of {size} allays at {:?}", nbt.node_list("Pos")))
}

fn entity_fault(expected: &DumpChunk, spawns: &[GeneratedEntity]) -> Option<String> {
    let mut ours = Vec::new();
    for spawn in spawns {
        if let Err(fault) = arrivals(spawn, &mut ours) {
            return Some(format!("an entity does not serialise: {fault:?}"));
        }
    }
    let ours: Vec<_> = ours
        .into_iter()
        .map(|nbt| (nbt.get_string("id").unwrap_or_default().to_owned(), nbt))
        .collect();
    if let Some(what) = oversized_allay_group(&ours) {
        return Some(what);
    }
    let ours = defined_by_the_game(ours);
    let wanted = defined_by_the_game(
        expected
            .entities
            .iter()
            .map(|entity| (entity.type_id.clone(), entity.nbt.clone()))
            .collect(),
    );
    if ours.len() != wanted.len() {
        return Some(format!(
            "entities: want {} ({}), got {} ({})",
            wanted.len(),
            wanted
                .iter()
                .map(|(id, nbt)| format!("{id} at {:?}", nbt.node_list("Pos")))
                .collect::<Vec<_>>()
                .join(", "),
            ours.len(),
            ours.iter()
                .map(|(id, nbt)| format!("{id} at {:?}", nbt.node_list("Pos")))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    for ((want_id, want), (id, got)) in wanted.iter().zip(&ours) {
        let got = canonical(got);
        let want = projected(want, &got);
        if id != want_id || want != got {
            return Some(format!(
                "entity {want_id}:\n  want {want:?}\n  got  {got:?}"
            ));
        }
    }
    None
}

fn level_generator(seed: i64, chunk: ColumnPos) -> WorldgenRandom {
    let packed = u64::from(chunk.x as u32) | u64::from(chunk.z as u32) << 32;
    WorldgenRandom::over(XoroshiroRandom::from_u128_seed(seed as u64, packed))
}

fn is_mob(id: &str) -> bool {
    matches!(
        id,
        "minecraft:witch"
            | "minecraft:cat"
            | "minecraft:elder_guardian"
            | "minecraft:evoker"
            | "minecraft:vindicator"
            | "minecraft:allay"
            | "minecraft:drowned"
            | "minecraft:chicken"
            | "minecraft:zombie_nautilus"
    )
}

struct MobSetup<'a> {
    tables: &'a VariantTables,
    ctx: SpawnContext,
    frequent_drowned: bool,
}

impl MobSetup<'_> {
    fn replayed(
        &self,
        expected: &[DumpEntity],
        mut rng: WorldgenRandom,
    ) -> Checked<Vec<NbtCompound>> {
        let mut out = Vec::new();
        let mut group = None;
        for entity in expected {
            let pos = entity
                .nbt
                .node_list("Pos")
                .or_fault("an entity has a Pos")?;
            let at = |axis: usize| {
                pos.get(axis)
                    .and_then(NbtTag::extract_double)
                    .map(|value| value.floor() as i32)
                    .or_fault("a Pos holds three doubles")
            };
            let at = BlockPos::new(at(0)?, at(1)?, at(2)?);
            let allay = entity.type_id == "minecraft:allay";
            if allay && group == Some(at) {
                continue;
            }
            group = allay.then_some(at);
            let spawned = match entity.type_id.as_str() {
                "minecraft:witch" => vec![witch(at, &mut rng)],
                "minecraft:cat" => vec![cat(at, &self.ctx, self.tables, &mut rng)],
                "minecraft:elder_guardian" => vec![elder_guardian(at, &mut rng)],
                "minecraft:evoker" => vec![evoker(at, &mut rng)],
                "minecraft:vindicator" => vec![vindicator(at, &mut rng)],
                "minecraft:allay" => allays(at, &mut rng),
                "minecraft:drowned" => vec![drowned(
                    at,
                    &self.ctx,
                    self.tables,
                    self.frequent_drowned,
                    &mut rng,
                )],
                _ => continue,
            };
            for mob in &spawned {
                arrivals(mob, &mut out)?;
            }
        }
        Ok(out)
    }

    fn fault(&self, expected: &[DumpEntity], rng: WorldgenRandom) -> Checked<Option<String>> {
        let wanted: Vec<_> = expected
            .iter()
            .filter(|entity| is_mob(&entity.type_id))
            .collect();
        let ours = self.replayed(expected, rng)?;
        if ours.len() != wanted.len() {
            return Ok(Some(format!(
                "replayed mobs: want {}, got {}",
                wanted.len(),
                ours.len()
            )));
        }
        for (want, mut got) in wanted.into_iter().zip(ours) {
            let id = got.get_string("id").unwrap_or_default().to_owned();
            got.child_tags.retain(|(key, _)| key != "id");
            let drawn = keys_the_level_generator_draws(&want.type_id);
            let mut kept = want.nbt.clone();
            kept.child_tags
                .retain(|(key, _)| got.node(key).is_some() || drawn.contains(&key.as_str()));
            let (kept, got) = (canonical(&kept), canonical(&got));
            if id != want.type_id || kept != got {
                return Ok(Some(format!(
                    "replayed {}:\n  want {kept:?}\n  got  {got:?}",
                    want.type_id
                )));
            }
        }
        Ok(None)
    }
}

fn cellar_positions_the_level_generator_fills(
    start: &Start,
    expected: &DumpStart,
) -> Checked<Vec<[i32; 3]>> {
    let Some(Piece::DesertPyramid(piece)) = start.pieces.first() else {
        return Ok(Vec::new());
    };
    let centre = expected
        .chunks
        .iter()
        .flat_map(|chunk| chunk.full.iter().flatten())
        .filter(|(_, state)| palette_name(*state) == "minecraft:blue_terracotta")
        .map(|(pos, _)| IVec3::from_array(*pos))
        .min_by_key(|pos| pos.y)
        .or_fault("the cellar holds blue terracotta")?;
    let at = |local| *world_pos(Some(piece.orientation), piece.bounds, local);
    let roof = (-2..=2).flat_map(|x| (-2..=2).map(move |z| IVec3::new(x, 4, z)));
    Ok(roof
        .chain([IVec3::new(-1, 3, 4), IVec3::new(0, 3, 4)])
        .map(|local| (centre + at(local) - at(IVec3::ZERO)).to_array())
        .collect())
}

fn either_sand(entries: &[([i32; 3], u32)], cellar: &[[i32; 3]]) -> Vec<([i32; 3], u32)> {
    let sand = dump().ok().and_then(|dump| {
        dump.palette
            .iter()
            .position(|name| name == "minecraft:sand")
    });
    entries
        .iter()
        .map(|&(pos, state)| match sand {
            Some(sand) if palette_name(state) == "minecraft:sandstone" && cellar.contains(&pos) => {
                (pos, sand as u32)
            }
            _ => (pos, state),
        })
        .collect()
}

fn compare_chunk(
    label: &str,
    expected: &DumpChunk,
    writes: &[(BlockPos, VoxelId)],
    block_entities: &[TypedBlockEntity],
    spawns: &[GeneratedEntity],
    rng: [i64; 2],
    cellar: &[[i32; 3]],
) -> Checked<Vec<String>> {
    let mut faults = Vec::new();
    let fault = |faults: &mut Vec<String>, what: String| faults.push(format!("{label}: {what}"));
    let written = written(writes);
    let palette = palette_index()?;
    let mut entries = Vec::with_capacity(written.len());
    for (pos, state) in &written {
        match palette.get(state) {
            Some(index) => entries.push((pos.to_array(), *index)),
            None => fault(
                &mut faults,
                format!(
                    "{} at {:?} is outside the oracle's palette",
                    state_named(*state),
                    pos.to_array()
                ),
            ),
        }
    }
    if written.len() as u32 != expected.count {
        fault(
            &mut faults,
            format!("count: want {}, got {}", expected.count, written.len()),
        );
    }
    if let Some(full) = &expected.full {
        if let Some((at, (want, got))) = either_sand(full, cellar)
            .iter()
            .zip(&either_sand(&entries, cellar))
            .enumerate()
            .find(|(_, (want, got))| want != got)
        {
            fault(
                &mut faults,
                format!(
                    "entry {at}: want {} at {:?}, got {} at {:?}",
                    palette_name(want.1),
                    want.0,
                    palette_name(got.1),
                    got.0
                ),
            );
        }
    } else if faults.is_empty() && fnv(&entries) != expected.hash {
        fault(&mut faults, "hash differs with the same count".to_owned());
    }

    if let Some(what) = block_entity_fault(label, expected, &written, block_entities) {
        fault(&mut faults, what);
    }
    if let Some(what) = entity_fault(expected, spawns) {
        fault(&mut faults, what);
    }
    if rng != expected.rng {
        fault(
            &mut faults,
            format!(
                "random after placement: want {:?}, got {rng:?}",
                expected.rng
            ),
        );
    }
    Ok(faults)
}

fn compare_start(
    frozen: &FrozenStructures,
    program: &FeatureProgram,
    case: &DumpCase,
    label: &str,
    start: &Start,
    expected: &DumpStart,
    faults: &mut Vec<String>,
) -> Checked {
    let id = start.structure;
    let structure = frozen
        .structures
        .get(id.0 as usize)
        .or_fault(format!("{label} has a structure"))?;
    assert_eq!(start.bounds, expected.bounds, "{label}: start box");
    assert_eq!(
        start.pieces.len() as u32,
        expected.pieces,
        "{label}: pieces"
    );
    assert_eq!(structure.step as u8, expected.step, "{label}: step");
    assert_eq!(structure.step_index, expected.index, "{label}: step index");
    let (min_y, height, _) = dimension(&case.dimension)?;
    let layout = ColumnLayout::new(min_y >> 4, (height >> 4) as u32)
        .or_fault("the dimension spans sections")?;
    let liquid = match &structure.kind {
        StructureKind::Jigsaw { config, .. } => config.liquid_settings,
        _ => LiquidSettings::default(),
    };
    let cellar = cellar_positions_the_level_generator_fills(start, expected)?;
    let mut region = region(case, start.bounds)?;
    let setup = MobSetup {
        tables: &frozen.variants,
        ctx: SpawnContext {
            structure: Some(id.0),
            biome: region.biome,
            moon_brightness: 1.0,
        },
        frequent_drowned: matches!(
            &structure.kind,
            StructureKind::OceanRuin(config)
                if config.frequent_drowned.contains(usize::from(region.biome))
        ),
    };
    for chunk in &expected.chunks {
        region.writes.clear();
        let world = region.world.clone();
        let mut buffers = FeatureBuffers::default();
        let mut run = program.run(&mut buffers.nested, &mut buffers.ore, &mut buffers.tree);
        let mut rng = WorldgenRandom::new(chunk.stream_seed as u64);
        let mut denied = DeniedAccesses::default();
        place_start(
            frozen,
            program,
            &mut run,
            &mut Site {
                volume: &mut region,
                states: &world,
                denied: &mut denied,
                rng: &mut rng,
            },
            start,
            column_clip(chunk.chunk, layout),
            liquid,
        )?;
        let spawns = run.spawns;
        let block_entities = std::mem::take(&mut region.block_entities)
            .iter()
            .map(|entity| TypedBlockEntity::from_compound(entity.saved()))
            .collect::<Result<Vec<_>, _>>()?;
        faults.extend(compare_chunk(
            &format!("{label} chunk {:?}", chunk.chunk),
            chunk,
            &region.writes,
            &by_position(&block_entities),
            &spawns,
            [rng.next_java_long(), rng.next_java_long()],
            &cellar,
        )?);
        if let Some(what) = setup.fault(&chunk.entities, level_generator(case.seed, chunk.chunk))? {
            faults.push(format!("{label} chunk {:?}: {what}", chunk.chunk));
        }
    }
    Ok(())
}

mod exhaustive {
    use super::*;

    #[test]
    fn structure_geometry_matches_the_oracle_chunk_by_chunk() -> Checked {
        let dump = dump()?;
        let frozen = frozen_shared();
        let program = program()?;
        let mut faults = Vec::new();
        let mut placed = 0;
        let mut chunks = 0;
        let mut mobs = 0;
        for case in &dump.cases {
            let label = format!(
                "{} {} base {} at {:?}",
                case.structure, case.biome, case.base, case.chunk
            );
            let ours = flat_start(frozen, case)?;
            let Some(expected) = &case.start else {
                assert!(
                    ours.is_none(),
                    "{label}: a start the reference does not have"
                );
                continue;
            };
            let Some(start) = ours else {
                panic!("{label}: no start where the reference has one");
            };
            compare_start(frozen, program, case, &label, &start, expected, &mut faults)?;
            chunks += expected.chunks.len();
            mobs += expected
                .chunks
                .iter()
                .flat_map(|chunk| &chunk.entities)
                .filter(|entity| is_mob(&entity.type_id))
                .count();
            placed += 1;
        }
        assert!(
            faults.is_empty(),
            "{} chunks differ; the first 20:\n{}",
            faults.len(),
            faults[..faults.len().min(20)].join("\n")
        );
        assert_eq!((placed, chunks, mobs), (75, 1751, 96));
        Ok(())
    }
}
