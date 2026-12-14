use super::super::fault::Checked;
use super::super::fault::Fault;
use super::super::fault::OrFault;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_seed_map::HeightProbe;
use mcrs_voxel::ColumnPos;
use std::sync::Arc;

use bytes::Buf;
use glam::IVec3;
use mcrs_minecraft_biome::source::BiomeSource;
use mcrs_minecraft_fixtures::fixture;
use mcrs_minecraft_worldgen_fixtures::dump_string;

use super::structures::preset;
use mcrs_minecraft_heightmap::{HeightmapKinds, heightmap_predicates};
use mcrs_minecraft_registry_fixtures::block_tags;
use mcrs_minecraft_registry_fixtures::blocks;
use mcrs_minecraft_registry_fixtures::corpus_climate;
use mcrs_minecraft_worldgen_corpus_fixtures::support::build_settings_router;
use mcrs_minecraft_worldgen_generator::structures::live_sets;
use mcrs_minecraft_worldgen_generator_fixtures::structures::frozen_shared;
use mcrs_minecraft_worldgen_seed_map::EndBiomes;
use mcrs_minecraft_worldgen_seed_map::base_height;
use mcrs_minecraft_worldgen_seed_map::{BiomeLookup, IndexInputs, StructureIndex};
use mcrs_minecraft_worldgen_structure::frozen::{DimensionStructureTables, StructureKind};
use mcrs_minecraft_worldgen_structure::site::Site;

const MAGIC: &[u8; 8] = b"MCSITES1";

struct DumpCase {
    chunk: ColumnPos,
    site: Option<(IVec3, bool)>,
}

struct DumpStructure {
    id: String,
    set: String,
    cases: Vec<DumpCase>,
}

struct DumpProbe {
    x: i32,
    z: i32,
    surface: i32,
    floor: i32,
}

struct DumpSelection {
    set: String,
    cases: Vec<(ColumnPos, Option<String>)>,
}

struct DumpSeed {
    seed: i64,
    rings: Vec<(String, Vec<(i32, i32)>)>,
    sites: Vec<(String, Vec<DumpStructure>)>,
    heights: Vec<(String, Vec<DumpProbe>)>,
    hardcoded: Vec<(String, Vec<DumpStructure>)>,
    selection: Vec<(String, Vec<DumpSelection>)>,
}

fn read_sites(r: &mut bytes::Bytes) -> Vec<(String, Vec<DumpStructure>)> {
    (0..r.get_u32_le())
        .map(|_| {
            let dimension = dump_string(r);
            let structures = (0..r.get_u32_le())
                .map(|_| DumpStructure {
                    id: dump_string(r),
                    set: dump_string(r),
                    cases: (0..r.get_u32_le())
                        .map(|_| {
                            let chunk = (r.get_i32_le(), r.get_i32_le());
                            let site = (r.get_u8() == 1).then(|| {
                                let position =
                                    IVec3::new(r.get_i32_le(), r.get_i32_le(), r.get_i32_le());
                                (position, r.get_u8() == 1)
                            });
                            DumpCase {
                                chunk: chunk.into(),
                                site,
                            }
                        })
                        .collect(),
                })
                .collect();
            (dimension, structures)
        })
        .collect()
}

fn read_dump() -> Vec<DumpSeed> {
    let source = fixture("structure_placement").file("structure_sites.bin");
    let mut r = bytes::Bytes::from(source.dump(MAGIC));
    let seeds = (0..r.get_u32_le())
        .map(|_| DumpSeed {
            seed: r.get_i64_le(),
            rings: (0..r.get_u32_le())
                .map(|_| {
                    let id = dump_string(&mut r);
                    let positions = (0..r.get_u32_le())
                        .map(|_| (r.get_i32_le(), r.get_i32_le()))
                        .collect();
                    (id, positions)
                })
                .collect(),
            sites: read_sites(&mut r),
            heights: (0..r.get_u32_le())
                .map(|_| {
                    let dimension = dump_string(&mut r);
                    let probes = (0..r.get_u32_le())
                        .map(|_| DumpProbe {
                            x: r.get_i32_le(),
                            z: r.get_i32_le(),
                            surface: r.get_i32_le(),
                            floor: r.get_i32_le(),
                        })
                        .collect();
                    (dimension, probes)
                })
                .collect(),
            hardcoded: read_sites(&mut r),
            selection: (0..r.get_u32_le())
                .map(|_| {
                    let dimension = dump_string(&mut r);
                    let sets = (0..r.get_u32_le())
                        .map(|_| DumpSelection {
                            set: dump_string(&mut r),
                            cases: (0..r.get_u32_le())
                                .map(|_| {
                                    let chunk = ColumnPos::new(r.get_i32_le(), r.get_i32_le());
                                    let selected =
                                        Some(dump_string(&mut r)).filter(|id| !id.is_empty());
                                    (chunk, selected)
                                })
                                .collect(),
                        })
                        .collect();
                    (dimension, sets)
                })
                .collect(),
        })
        .collect();
    assert!(!r.has_remaining(), "trailing bytes in {}", source.name());
    seeds
}

pub(crate) struct Dimension {
    pub(crate) settings: &'static str,
    pub(crate) source: BiomeSource,
    pub(crate) accessor_min_y: i32,
    pub(crate) accessor_height: i32,
}

pub(crate) fn dimension(id: &str) -> Checked<Dimension> {
    let dimension = match id {
        "minecraft:overworld" => Dimension {
            settings: "overworld",
            source: preset("minecraft:overworld"),
            accessor_min_y: -64,
            accessor_height: 384,
        },
        "minecraft:the_nether" => Dimension {
            settings: "nether",
            source: preset("minecraft:nether"),
            accessor_min_y: 0,
            accessor_height: 256,
        },
        "minecraft:the_end" => Dimension {
            settings: "end",
            source: BiomeSource::TheEnd,
            accessor_min_y: 0,
            accessor_height: 256,
        },
        other => {
            return Err(Fault::new(format!(
                "the dump names an unexpected dimension {other}"
            )));
        }
    };
    Ok(dimension)
}

pub(crate) fn build_index(dimension: &Dimension, seed: i64) -> Checked<StructureIndex> {
    let frozen = frozen_shared();
    let source = &dimension.source;
    let mask =
        mcrs_minecraft_worldgen_generator_fixtures::feature_programs::possible_biome_mask(source);
    let tables = DimensionStructureTables {
        frozen: Arc::clone(frozen),
        live: live_sets(frozen, &mask)?,
    };
    let biomes = match source {
        BiomeSource::MultiNoise(multi) => BiomeLookup::MultiNoise(
            mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::preset_tables()
                .table_of(multi)?,
        ),
        BiomeSource::TheEnd => BiomeLookup::TheEnd(
            EndBiomes::from_lookup(|key| {
                mcrs_minecraft_registry_fixtures::biome_id(
                    mcrs_minecraft_registry_fixtures::test_registries(),
                    &key.location().to_string(),
                )
                .ok()
            })
            .or_fault("the end biomes")?,
        ),
        _ => return Err(Fault::new("the dimension has no structure biome lookup")),
    };
    StructureIndex::new(IndexInputs {
        tables: Arc::new(tables),
        seed,
        terrain: Arc::new(build_settings_router(dimension.settings, seed as u64)?),
        biomes,
        predicates: heightmap_predicates(blocks(), block_tags().or_fault("the block tags")?),
        world: Arc::clone(
            mcrs_minecraft_worldgen_generator_fixtures::fill_contexts::world_states(),
        ),
        climate: Arc::clone(corpus_climate().or_fault("the corpus climate")?),
        accessor_min_y: dimension.accessor_min_y,
        accessor_height: dimension.accessor_height,
    })
    .map_err(|error| Fault::new(format!("the corpus places no set at the origin: {error}")))
}

const RING_DIVERGENCE_BUDGET: usize = if mcrs_minecraft_worldgen_density::FAST_PROFILE {
    1
} else {
    0
};
const RING_WINDOW_CHUNKS: i32 = 15;

fn assert_base_heights_match_the_oracle(dump: &[DumpSeed], dimensions: usize) -> Checked {
    let predicates = heightmap_predicates(blocks(), block_tags().or_fault("the block tags")?);
    for entry in dump {
        assert_eq!(entry.heights.len(), 2);
        for (dimension_id, probes) in entry.heights.iter().take(dimensions) {
            let dimension = dimension(dimension_id)?;
            let router = build_settings_router(dimension.settings, entry.seed as u64)?;
            let mut height_probe = HeightProbe::default();
            assert_eq!(probes.len(), 64);
            for probe in probes {
                let mut height = |kind| {
                    base_height(
                        &router,
                        &mut height_probe,
                        |state| predicates.get(state).contains(kind),
                        probe.x,
                        probe.z,
                        dimension.accessor_min_y,
                        dimension.accessor_height,
                    )
                };
                let label = format!(
                    "seed {} {dimension_id} ({}, {})",
                    entry.seed, probe.x, probe.z
                );
                assert_eq!(
                    height(HeightmapKinds::SURFACE),
                    probe.surface,
                    "{label}: WORLD_SURFACE_WG"
                );
                assert_eq!(
                    height(HeightmapKinds::SOLID),
                    probe.floor,
                    "{label}: OCEAN_FLOOR_WG"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn base_heights_match_the_oracle() -> Checked {
    assert_base_heights_match_the_oracle(&read_dump()[..1], 1)
}

mod exhaustive {
    use super::*;

    #[test]
    fn base_heights_match_the_oracle_at_every_seed_and_dimension() -> Checked {
        assert_base_heights_match_the_oracle(&read_dump(), 2)
    }

    #[test]
    fn stronghold_rings_match_the_oracle() {
        let dump = read_dump();
        let frozen = frozen_shared();
        let mut diverged = Vec::new();
        for entry in &dump {
            let index = build_index(
                &dimension("minecraft:overworld").expect("a known dimension"),
                entry.seed,
            )
            .expect("the structure index");
            assert_eq!(entry.rings.len(), 1);
            for (set_id, positions) in &entry.rings {
                let set = frozen.set_ids[&ResourceLocationBuf::read(set_id).unwrap()];
                let ours = index.rings(set).unwrap();
                assert_eq!(ours.len(), positions.len(), "seed {}: {set_id}", entry.seed);
                for (i, (&ColumnPos { x, z }, &(ox, oz))) in ours.iter().zip(positions).enumerate()
                {
                    if (x, z) == (ox, oz) {
                        continue;
                    }
                    assert!(
                        (x - ox).abs() <= RING_WINDOW_CHUNKS
                            && (z - oz).abs() <= RING_WINDOW_CHUNKS,
                        "seed {}: {set_id} #{i} ours ({x}, {z}) oracle ({ox}, {oz}) is outside the biome window",
                        entry.seed
                    );
                    diverged.push((entry.seed, i, (x, z), (ox, oz)));
                }
            }
        }
        assert!(
            diverged.len() <= RING_DIVERGENCE_BUDGET,
            "{} ring positions diverged, budget {RING_DIVERGENCE_BUDGET}: {diverged:?}",
            diverged.len()
        );
    }

    fn check_site(
        label: &str,
        site: Option<Site>,
        expected: Option<(IVec3, bool)>,
    ) -> Option<bool> {
        let (site, (position, ok)) = site.zip(expected)?;
        assert_eq!(site.position, position, "{label}: position");
        assert_eq!(site.biome_ok, ok, "{label}: biome");
        Some(ok)
    }

    #[test]
    fn structure_sites_match_the_oracle() {
        let dump = read_dump();
        assert_eq!(dump.len(), 5, "the dump lost seeds");
        let frozen = frozen_shared();
        let mut cases = 0;
        let mut present = 0;
        let mut biome_ok = 0;
        for entry in &dump {
            let seed = entry.seed;
            assert_eq!(entry.sites.len(), 2);
            for (dimension_id, structures) in &entry.sites {
                let index = build_index(&dimension(dimension_id).expect("a known dimension"), seed)
                    .expect("the structure index");
                for structure in structures {
                    let set = frozen.set_ids[&ResourceLocationBuf::read(&structure.set).unwrap()];
                    let id =
                        frozen.structure_ids[&ResourceLocationBuf::read(&structure.id).unwrap()];
                    assert_eq!(structure.cases.len(), 16, "{}: cases", structure.id);
                    for case in &structure.cases {
                        let ColumnPos { x, z } = case.chunk;
                        let label = format!("seed {seed} {} at chunk ({x}, {z})", structure.id);
                        assert!(index.gate(set, case.chunk), "{label}: gate");
                        let site = index.site(case.chunk, id);
                        assert_eq!(site.is_some(), case.site.is_some(), "{label}: present");
                        cases += 1;
                        let ok = check_site(&label, site, case.site);
                        present += u32::from(ok.is_some());
                        biome_ok += u32::from(ok == Some(true));
                    }
                }
            }
        }
        assert_eq!((cases, present, biome_ok), (5 * 28 * 16, 295, 206));
    }

    #[test]
    fn hardcoded_sites_match_the_oracle() {
        let dump = read_dump();
        let frozen = frozen_shared();
        let mut cases = 0;
        let mut present = 0;
        let mut biome_ok = 0;
        for entry in &dump {
            let seed = entry.seed;
            assert_eq!(entry.hardcoded.len(), 2);
            for (dimension_id, structures) in &entry.hardcoded {
                let index = build_index(&dimension(dimension_id).expect("a known dimension"), seed)
                    .expect("the structure index");
                for structure in structures {
                    let id =
                        frozen.structure_ids[&ResourceLocationBuf::read(&structure.id).unwrap()];
                    assert!(!matches!(
                        frozen.structures[id.0 as usize].kind,
                        StructureKind::Jigsaw { .. } | StructureKind::Mineshaft { .. }
                    ));
                    assert_eq!(structure.cases.len(), 16, "{}: cases", structure.id);
                    for case in &structure.cases {
                        let ColumnPos { x, z } = case.chunk;
                        let label = format!("seed {seed} {} at chunk ({x}, {z})", structure.id);
                        let site = index.site(case.chunk, id);
                        assert_eq!(site.is_some(), case.site.is_some(), "{label}: present");
                        cases += 1;
                        let ok = check_site(&label, site, case.site);
                        present += u32::from(ok.is_some());
                        biome_ok += u32::from(ok == Some(true));
                    }
                }
            }
        }
        assert_eq!((cases, present, biome_ok), (5 * 21 * 16, 866, 447));
    }

    #[test]
    fn set_selection_matches_the_oracle() {
        let dump = read_dump();
        let frozen = frozen_shared();
        let mut cases = 0;
        let mut selected = 0;
        for entry in &dump {
            let seed = entry.seed;
            assert_eq!(entry.selection.len(), 2);
            for (dimension_id, sets) in &entry.selection {
                let index = build_index(&dimension(dimension_id).expect("a known dimension"), seed)
                    .expect("the structure index");
                for dumped in sets {
                    let set = frozen.set_ids[&ResourceLocationBuf::read(&dumped.set).unwrap()];
                    assert_eq!(dumped.cases.len(), 16, "{}: cases", dumped.set);
                    for (chunk, expected) in &dumped.cases {
                        let ColumnPos { x, z } = *chunk;
                        let label = format!("seed {seed} {} at chunk ({x}, {z})", dumped.set);
                        let ours = index
                            .selected(set, *chunk)
                            .map(|id| frozen.structures[id.0 as usize].id.to_string());
                        assert_eq!(ours, *expected, "{label}");
                        cases += 1;
                        selected += u32::from(ours.is_some());
                    }
                }
            }
        }
        assert_eq!((cases, selected), (5 * 21 * 16, 660));
    }

    #[test]
    fn site_positions_ignore_the_top_sixteen_seed_bits() {
        let dump = read_dump();
        let frozen = frozen_shared();
        for entry in &dump {
            for (dimension_id, structures) in &entry.sites {
                let dimension = dimension(dimension_id).expect("a known dimension");
                let index = build_index(&dimension, entry.seed).expect("the structure index");
                let flipped = build_index(&dimension, entry.seed ^ (0xFFFF << 48))
                    .expect("the structure index");
                let mut checked = 0;
                let hardcoded = entry
                    .hardcoded
                    .iter()
                    .find(|(id, _)| id == dimension_id)
                    .map(|(_, structures)| structures.as_slice())
                    .unwrap_or_default();
                for structure in structures.iter().chain(hardcoded) {
                    let id =
                        frozen.structure_ids[&ResourceLocationBuf::read(&structure.id).unwrap()];
                    let reads_a_height = match &frozen.structures[id.0 as usize].kind {
                        StructureKind::Jigsaw { config, .. } => {
                            config.project_start_to_heightmap.is_some()
                        }
                        StructureKind::Fortress | StructureKind::Stronghold => false,
                        _ => true,
                    };
                    if reads_a_height {
                        continue;
                    }
                    for case in structure.cases.iter().take(3) {
                        let label =
                            format!("seed {} {} at {:?}", entry.seed, structure.id, case.chunk);
                        let expected = index.site(case.chunk, id).expect(&label).position;
                        let actual = flipped.site(case.chunk, id).expect(&label).position;
                        assert_eq!(actual, expected, "{label}");
                        checked += 1;
                    }
                }
                assert!(
                    checked > 0,
                    "seed {} {dimension_id}: nothing checked",
                    entry.seed
                );
            }
        }
    }
}
