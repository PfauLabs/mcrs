use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_voxel::{BlockPos, BoundingBox, ColumnPos};
use std::collections::HashMap;
use std::sync::Arc;

use fixedbitset::FixedBitSet;
use glam::IVec3;
use mcrs_minecraft_biome::parameter_list::Preset;

use super::super::fault::Checked;
use super::super::fault::Fault;
use super::super::fault::OrFault;
use super::structures::preset;
use mcrs_minecraft_heightmap::heightmap_predicates;
use mcrs_minecraft_registry_fixtures::block_tags;
use mcrs_minecraft_registry_fixtures::blocks;
use mcrs_minecraft_registry_fixtures::corpus_biomes;
use mcrs_minecraft_registry_fixtures::corpus_climate;
use mcrs_minecraft_worldgen_corpus_fixtures::support::build_settings_router;
use mcrs_minecraft_worldgen_generator::structures::live_sets;
use mcrs_minecraft_worldgen_generator_fixtures::ladder::structure_dimension;
use mcrs_minecraft_worldgen_generator_fixtures::structures::frozen_shared;
use mcrs_minecraft_worldgen_seed_map::MultiNoiseBiomeTable;
use mcrs_minecraft_worldgen_seed_map::StartBuffers;
use mcrs_minecraft_worldgen_seed_map::{
    ColumnBiomes, MAX_STRUCTURE_DISTANCE, StartTile, StructureIndex,
};
use mcrs_minecraft_worldgen_structure::frozen::{DimensionStructureTables, SetId, StructureId};
use mcrs_minecraft_worldgen_structure::locate::locate_pos;
use mcrs_minecraft_worldgen_structure::piece::Start;
use mcrs_minecraft_worldgen_structure::site::Stub;

const SEED: u64 = 12345;

fn overworld() -> Checked<StructureIndex> {
    let frozen = frozen_shared();
    let source = preset("minecraft:overworld");
    let mask =
        mcrs_minecraft_worldgen_generator_fixtures::feature_programs::possible_biome_mask(&source);
    let tables = DimensionStructureTables {
        frozen: Arc::clone(frozen),
        live: live_sets(frozen, &mask)?,
    };
    let biomes = MultiNoiseBiomeTable::of_preset(
        Preset::Overworld,
        corpus_biomes().or_fault("the corpus biomes")?,
    )?;
    StructureIndex::new(
        Arc::new(tables),
        Arc::new(build_settings_router("overworld", SEED)?),
        ColumnBiomes::MultiNoise(Arc::new(biomes)),
        heightmap_predicates(blocks(), block_tags().or_fault("the block tags")?),
        Arc::default(),
        Arc::clone(corpus_climate().or_fault("the corpus climate")?),
        ColumnLayout::new(-4, 24).or_fault("the overworld extent")?,
    )
    .map_err(|error| Fault::new(format!("the corpus places no set at the origin: {error}")))
}

fn plains_villages() -> Checked<StructureIndex> {
    let frozen = frozen_shared();
    let villages = set("minecraft:villages")?;
    let plains = mcrs_minecraft_registry_fixtures::biome_id(
        mcrs_minecraft_registry_fixtures::test_registries(),
        "minecraft:plains",
    )?;
    let mut mask = FixedBitSet::with_capacity(
        corpus_biomes()
            .or_fault("the corpus biomes")?
            .values()
            .len(),
    );
    mask.insert(plains.index());
    let tables = DimensionStructureTables {
        frozen: Arc::clone(frozen),
        live: live_sets(frozen, &mask)?
            .into_iter()
            .filter(|(set, _)| *set == villages)
            .collect(),
    };
    StructureIndex::new(
        Arc::new(tables),
        Arc::new(build_settings_router("overworld", SEED)?),
        ColumnBiomes::Fixed(plains.narrow()?),
        heightmap_predicates(blocks(), block_tags().or_fault("the block tags")?),
        Arc::default(),
        Arc::clone(corpus_climate().or_fault("the corpus climate")?),
        ColumnLayout::new(-4, 24).or_fault("the overworld extent")?,
    )
    .map_err(|error| Fault::new(format!("the corpus places no set at the origin: {error}")))
}

fn set(id: &str) -> Checked<SetId> {
    let location = ResourceLocationBuf::read(id)?;
    frozen_shared()
        .set_id(&location)
        .or_fault(format!("no set {id}"))
}

fn structure(id: &str) -> Checked<StructureId> {
    let location = ResourceLocationBuf::read(id)?;
    frozen_shared()
        .structure_id(&location)
        .or_fault(format!("no structure {id}"))
}

fn outward() -> impl Iterator<Item = (i32, i32)> {
    (0..128i32).flat_map(|radius| {
        (-radius..=radius).flat_map(move |x| {
            (-radius..=radius)
                .filter(move |z| x.abs() == radius || z.abs() == radius)
                .map(move |z| (x, z))
        })
    })
}

#[test]
fn the_index_locates_the_nearest_starts_and_lists_reaching_ones_in_their_order() -> Checked {
    let index = overworld()?;
    the_nearest_village_cell_yields_a_start(&index)?;
    locate_answers_the_nearest_stronghold_ring_position(&index)?;
    reaching_over_tiles_lists_the_starts_the_memo_lists_in_its_order(&index)?;
    let index = plains_villages()?;
    let column = ColumnPos::new(-31, 72);
    let structure = self::structure("minecraft:village_plains")?;
    let covering = |chunk: ColumnPos| {
        (
            chunk,
            Start {
                structure,
                pieces: Vec::new(),
                bounds: BoundingBox {
                    min: column.min_block(0),
                    max: BlockPos::new(chunk.min_block(0).x, 0, column.min_block(0).z),
                },
            },
        )
    };
    let near = covering(ColumnPos::new(column.x + 8, column.z));
    let far = covering(ColumnPos::new(column.x + 9, column.z));
    assert!(StartTile::reaching(column).contains(&StartTile::containing(far.0)));
    let mut tiles: HashMap<StartTile, Vec<(ColumnPos, Start)>> = HashMap::new();
    tiles
        .entry(StartTile::containing(near.0))
        .or_default()
        .push(near.clone());
    tiles
        .entry(StartTile::containing(far.0))
        .or_default()
        .push(far);
    assert_eq!(
        index.reaching_where(
            column,
            |tile| tiles.get(&tile).map_or(&[][..], Vec::as_slice),
            |_| true
        ),
        vec![near]
    );
    Ok(())
}

fn the_nearest_village_cell_yields_a_start(index: &StructureIndex) -> Checked {
    let villages = set("minecraft:villages")?;
    let frozen = frozen_shared();
    let entries: Vec<_> = frozen
        .sets()
        .get(usize::from(villages.0))
        .or_fault("the villages set")?
        .entries
        .iter()
        .map(|(structure, _)| *structure)
        .collect();

    let mut buffers = StartBuffers::default();
    let mut reader = index.reader(&mut buffers);
    let (chunk, (structure, site)) = outward()
        .map(ColumnPos::from)
        .filter(|&chunk| index.gate(villages, chunk))
        .find_map(|chunk| Some((chunk, reader.selected(villages, chunk)?)))
        .or_fault("a village within 128 chunks of the origin")?;
    assert!(entries.contains(&structure));
    assert!(site.biome_ok);
    assert_eq!(
        reader.site(chunk, structure).or_fault("the village site")?,
        site
    );
    let corner = chunk.min_block(0);
    assert!((site.position.x - corner.x).abs() <= 16);
    assert!((site.position.z - corner.z).abs() <= 16);
    let Stub::Jigsaw { centre, .. } = &site.stub else {
        return Err(Fault::new("a village site is a jigsaw site"));
    };
    assert!(centre.bounds.min.y < site.position.y && site.position.y < centre.bounds.max.y);
    assert_eq!(centre.ground_level_delta, 1);
    Ok(())
}

fn locate_answers_the_nearest_stronghold_ring_position(index: &StructureIndex) -> Checked {
    let frozen = frozen_shared();
    let strongholds = set("minecraft:strongholds")?;
    let stronghold = structure("minecraft:stronghold")?;
    let origin = IVec3::new(0, 64, 0);
    let (found, structure) = index
        .locate(origin, &[stronghold])
        .or_fault("a stronghold ring position passes its biome test")?;
    assert_eq!(structure, stronghold);

    let distance = |chunk: &ColumnPos| {
        let centre = chunk.middle_block(32).as_ivec3();
        centre.as_dvec3().distance_squared(origin.as_dvec3())
    };
    let mut buffers = StartBuffers::default();
    let mut reader = index.reader(&mut buffers);
    let expected = index
        .rings(strongholds)
        .or_fault("the stronghold rings")?
        .iter()
        .filter(|&&chunk| {
            reader
                .site(chunk, stronghold)
                .is_some_and(|site| site.biome_ok)
        })
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        .copied()
        .or_fault("a stronghold ring position passes its biome test")?;
    let placement = &frozen
        .sets()
        .get(usize::from(strongholds.0))
        .or_fault("the strongholds set")?
        .placement;
    assert_eq!(found, locate_pos(placement, expected));
    assert!(index.gate(strongholds, expected));
    let (selected, site) = reader
        .selected(strongholds, expected)
        .or_fault("the stronghold site")?;
    assert_eq!(selected, stronghold);
    assert_eq!(site.position, expected.min_block(0).as_ivec3());
    Ok(())
}

#[test]
fn the_four_tiles_of_a_column_hold_every_chunk_within_eight() {
    let columns = [
        (0, 0),
        (-1, -1),
        (7, 8),
        (8, 8),
        (9, -9),
        (-24, 40),
        (-25, -8),
        (23, 24),
    ];
    for column in columns.map(ColumnPos::from) {
        let tiles = StartTile::reaching(column);
        for (i, tile) in tiles.iter().enumerate() {
            assert!(!tiles[..i].contains(tile), "{column:?}: {tile:?} twice");
        }
        for tile in tiles {
            assert!(
                column
                    .square(MAX_STRUCTURE_DISTANCE)
                    .any(|chunk| StartTile::containing(chunk) == tile),
                "{column:?}: {tile:?} holds no chunk of the square"
            );
        }
        for chunk in column.square(MAX_STRUCTURE_DISTANCE) {
            let tile = StartTile::containing(chunk);
            assert!(
                tiles.contains(&tile),
                "{column:?}: {chunk:?} in {tile:?} outside {tiles:?}"
            );
            assert!(
                tile.chunks().any(|c| c == chunk),
                "{tile:?} does not list {chunk:?}"
            );
        }
    }
    assert_eq!(
        StartTile::containing(ColumnPos::new(-1, 16)),
        StartTile { x: -1, z: 1 }
    );
    assert_eq!(StartTile { x: -1, z: 0 }.chunks().count(), 256);
}

fn assert_tiles_agree(index: &StructureIndex, centre: ColumnPos) -> (usize, usize, usize) {
    let columns: Vec<ColumnPos> = centre.square(MAX_STRUCTURE_DISTANCE).collect();
    let mut tiles: HashMap<StartTile, Vec<(ColumnPos, Start)>> = HashMap::new();
    let mut buffers = StartBuffers::default();
    let mut reader = index.reader(&mut buffers);
    for tile in columns
        .iter()
        .flat_map(|&column| StartTile::reaching(column))
    {
        tiles
            .entry(tile)
            .or_insert_with(|| reader.tile_starts(tile));
    }
    let (mut crowded, mut crossing, mut found) = (0, 0, 0);
    let expected = index.starts_reaching_each(&columns);
    for (column, expected) in columns.into_iter().zip(expected) {
        let new = index.reaching_where(
            column,
            |tile| tiles.get(&tile).map_or(&[][..], Vec::as_slice),
            |_| true,
        );
        assert_eq!(new, expected, "{column:?}");
        assert_eq!(
            index.beard_from(column, new.iter().map(|(_, start)| start)),
            index.beard_from(column, expected.iter().map(|(_, start)| start)),
            "{column:?}"
        );
        crowded += usize::from(new.len() >= 2);
        found += usize::from(!new.is_empty());
        let first = new.first().map(|(chunk, _)| StartTile::containing(*chunk));
        crossing += usize::from(
            new.iter()
                .any(|(chunk, _)| Some(StartTile::containing(*chunk)) != first),
        );
    }
    (crowded, crossing, found)
}

fn reaching_over_tiles_lists_the_starts_the_memo_lists_in_its_order(
    index: &StructureIndex,
) -> Checked {
    let village = structure_dimension("minecraft:village_plains", "minecraft:plains");
    let fixed = assert_tiles_agree(&village.ctx.structures, village.centre);
    let villages = set("minecraft:villages")?;
    let mut buffers = StartBuffers::default();
    let mut reader = index.reader(&mut buffers);
    let centre = outward()
        .map(ColumnPos::from)
        .find(|&chunk| index.gate(villages, chunk) && reader.selected(villages, chunk).is_some())
        .or_fault("a village within 128 chunks of the origin")?;
    let noise = assert_tiles_agree(index, centre);
    assert!(
        fixed.0 > 0,
        "no column of the fixed dimension saw two starts, so the order went untested"
    );
    assert!(
        fixed.1 > 0,
        "no column of the fixed dimension drew starts from two tiles"
    );
    assert!(
        noise.2 > 0,
        "no column of the multi-noise dimension had a start, so only empty lists were compared"
    );
    Ok(())
}

mod exhaustive {
    use super::*;

    #[test]
    fn the_corner_columns_a_village_crosses_find_its_start() {
        let frozen = frozen_shared();
        let index = plains_villages().expect("the plains villages index");
        let village = frozen
            .structure_id(&ResourceLocationBuf::read("minecraft:village_plains").unwrap())
            .unwrap();
        let chunk = ColumnPos::new(-31, 72);
        let (_, start) = index
            .starts_reaching(chunk)
            .into_iter()
            .find(|(from, start)| *from == chunk && start.structure == village)
            .expect("a plains village starts in the chunk");

        let bounds = start.bounds;
        let farthest = [
            (bounds.min.x >> 4) - chunk.x,
            (bounds.max.x >> 4) - chunk.x,
            (bounds.min.z >> 4) - chunk.z,
            (bounds.max.z >> 4) - chunk.z,
        ]
        .into_iter()
        .map(i32::abs)
        .max()
        .unwrap();
        assert_eq!(
            farthest, 7,
            "the village no longer reaches seven chunks out"
        );
        for x in [bounds.min.x >> 4, bounds.max.x >> 4] {
            for z in [bounds.min.z >> 4, bounds.max.z >> 4] {
                let column = ColumnPos::new(x, z);
                assert!(
                    index
                        .starts_reaching(column)
                        .iter()
                        .any(|(from, found)| *from == chunk && found.structure == village),
                    "{column:?} is crossed by the village started in {chunk:?} and does not find it"
                );
            }
        }
    }
}
