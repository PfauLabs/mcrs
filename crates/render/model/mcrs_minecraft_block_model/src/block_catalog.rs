use crate::bake::BlockModels;
use crate::block_build::build_one;
use crate::catalog_failure::CatalogFailure;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_mesh_block::block::BlockInfo;
use mcrs_minecraft_model_file::property_table::PropertyTable;
use mcrs_minecraft_resource_set::atlas::SpriteRegistry;
use mcrs_minecraft_resource_set::resource_set::ResourceSet;
use mcrs_voxel::BlockStateId;

use crate::block_state_key::state_key;

pub struct Catalog {
    pub blocks: Vec<BlockInfo>,
    pub sprites: SpriteRegistry,
    pub failures: Vec<CatalogFailure>,
}

pub fn empty() -> Catalog {
    Catalog {
        blocks: Vec::new(),
        sprites: SpriteRegistry::default(),
        failures: Vec::new(),
    }
}

pub fn extend(
    pack: &ResourceSet,
    catalog: &mut Catalog,
    definitions: &BlockDefinitions,
    ids: &[u16],
) {
    let mut models = BlockModels::new(pack);
    if catalog.blocks.len() < definitions.state_count() {
        catalog
            .blocks
            .resize(definitions.state_count(), BlockInfo::default());
    }
    for &id in ids {
        let Some(id_state) = BlockStateId::checked(id, definitions.state_count()) else {
            catalog.failures.push(CatalogFailure::PastStates {
                id,
                count: definitions.state_count(),
            });
            continue;
        };
        let (Some(state), Some(block), Some(owner)) = (
            state_key(definitions, id_state),
            definitions.block_index(id_state).and_then(Block::from_id),
            definitions.owner(id_state),
        ) else {
            catalog.failures.push(CatalogFailure::NoOwner { id });
            continue;
        };
        let data = definitions.state(id_state);
        match build_one(
            &mut models,
            block,
            &state,
            &PropertyTable::of_block(&owner.properties),
            data,
            definitions.shape(data.occlusion_shape),
            &mut catalog.sprites,
        ) {
            Ok(info) => {
                if let Some(slot) = catalog.blocks.get_mut(usize::from(id)) {
                    *slot = info;
                }
            }
            Err(cause) => catalog.failures.push(CatalogFailure::Build {
                state: state.label(),
                cause,
            }),
        }
    }
    for error in models.take_lacking() {
        let failure = CatalogFailure::Texture(error);
        if !catalog.failures.contains(&failure) {
            catalog.failures.push(failure);
        }
    }
    catalog
        .failures
        .extend(models.finish().into_iter().map(CatalogFailure::Content));
}

#[cfg(test)]
pub fn corpus() -> &'static BlockDefinitions {
    &corpus_blocks().0
}

#[cfg(test)]
pub fn corpus_blocks() -> &'static mcrs_minecraft_block::definition::Blocks {
    &mcrs_minecraft_registry_fixtures::test_corpus().0
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_core::Direction;
    use mcrs_minecraft_resource_pack::{PackError, RgbaImage};
    use mcrs_minecraft_resource_set::sprite_atlas::MISSING_SPRITE;
    use mcrs_minecraft_resource_set::sprite_atlas::SpriteLimits;
    use mcrs_minecraft_resource_set::sprite_error::SpriteError;

    fn a_global_state_id_names_the_block_and_every_property_it_stands_for() {
        let corpus = corpus();
        assert_eq!(
            state_key(corpus, corpus.default_state("minecraft:stone").unwrap())
                .unwrap()
                .label(),
            "minecraft:stone",
            "a block with no properties is named on its own"
        );

        let slab = corpus
            .block("minecraft:oak_slab")
            .expect("the corpus has oak slabs");
        for id in (0..slab.state_count).filter_map(|offset| slab.state_at(offset)) {
            let key = state_key(corpus, id).unwrap();
            assert_eq!(key.name, "minecraft:oak_slab");
            assert_eq!(key.props.len(), slab.properties.0.len());
            let walked = key
                .props
                .iter()
                .try_fold(slab.base_state_id, |at, (property, value)| {
                    slab.with_text(at, property, value)
                });
            assert_eq!(
                walked,
                Some(id),
                "{} does not lead back to the state it was read from",
                key.label(),
            );
        }
    }

    fn a_texture_that_cannot_be_read_draws_the_missing_sprite_on_its_faces_only() {
        const STONE: &str = "minecraft/textures/block/stone.png";
        let corpus = corpus();
        let log = corpus
            .block("minecraft:oak_log")
            .expect("the corpus has oak logs");
        let states: Vec<u16> = (0..log.state_count)
            .filter_map(|offset| log.state_at(offset))
            .map(u16::from)
            .collect();
        let face = |texture: &str| format!(r##"{{"texture":"#{texture}","cullface":"up"}}"##);
        let model = |lacking: &str| {
            let faces: Vec<String> = Direction::ALL
                .into_iter()
                .map(|dir| {
                    let slot = if dir == Direction::Up { "bad" } else { "good" };
                    let name = dir.name();
                    face(slot)
                        .replace("\"up\"", &format!("\"{name}\""))
                        .replacen('{', &format!("\"{name}\":{{"), 1)
                })
                .collect();
            format!(
                r#"{{"textures":{{"good":"block/stone","bad":"{lacking}"}},"elements":[{{"from":[0,0,0],"to":[16,16,16],"faces":{{{}}}}}]}}"#,
                faces.join(",")
            )
        };
        let cases = [
            (
                "block/absent",
                SpriteError::NotInPack {
                    path: "minecraft/textures/block/absent.png".to_owned(),
                },
            ),
            (
                "block/undecodable",
                SpriteError::Pack(PackError::Image {
                    path: "minecraft/textures/block/undecodable.png".to_owned(),
                    pack: "vanilla".to_owned(),
                    error: RgbaImage::decode_png(b"not a png").unwrap_err(),
                }),
            ),
        ];
        let stone = ResourceSet::corpus().unwrap().get(STONE).unwrap().to_vec();
        for (texture, error) in cases {
            let pack = ResourceSet::from_files(
                [
                    (STONE, stone.clone()),
                    (
                        "minecraft/textures/block/undecodable.png",
                        b"not a png".to_vec(),
                    ),
                    (
                        "minecraft/blockstates/oak_log.json",
                        br#"{"variants":{"":{"model":"block/holed"}}}"#.to_vec(),
                    ),
                    (
                        "minecraft/models/block/holed.json",
                        model(texture).into_bytes(),
                    ),
                ]
                .map(|(path, bytes)| (path.to_owned(), bytes)),
            )
            .unwrap();
            let mut catalog = empty();
            extend(&pack, &mut catalog, corpus, &states);
            extend(&pack, &mut catalog, corpus, &states);
            assert_eq!(
                catalog.failures,
                [CatalogFailure::Texture(error)],
                "{texture}"
            );
            let good = catalog
                .sprites
                .intern(&pack, "minecraft:block/stone")
                .unwrap();
            let missing = catalog.sprites.intern(&pack, MISSING_SPRITE).unwrap();
            let drawn = states.iter().map(|&id| {
                catalog.blocks[usize::from(id)]
                    .cube
                    .unwrap_or_else(|| panic!("{texture}: the state {id} is a cube"))
                    .map(|face| face.sprite)
            });
            let expected =
                Direction::ALL.map(|dir| if dir == Direction::Up { missing } else { good });
            for sprites in drawn {
                assert_eq!(sprites, expected, "{texture}");
            }
        }
    }

    #[test]
    fn the_corpus_catalog_names_its_states_and_draws_missing_textures_as_missing() {
        a_global_state_id_names_the_block_and_every_property_it_stands_for();
        a_texture_that_cannot_be_read_draws_the_missing_sprite_on_its_faces_only();
    }

    mod exhaustive {
        use super::*;
        use mcrs_minecraft_item_model::item_model_bake::bake_all;

        #[test]
        fn every_item_bakes_after_every_block_state() {
            let (pack, definitions) = (ResourceSet::corpus().unwrap(), corpus());
            let mut catalog = empty();
            let states: Vec<u16> = (0..definitions.state_count() as u16).collect();
            catalog.sprites.load_atlases(pack, SpriteLimits::default());
            extend(pack, &mut catalog, definitions, &states);
            assert_eq!(catalog.failures, []);
            let baked = bake_all(pack, &mut catalog.sprites).unwrap();
            assert!(baked.problems.is_empty(), "{:?}", baked.problems);
            assert_eq!(baked.content_errors, []);
        }
    }
}
