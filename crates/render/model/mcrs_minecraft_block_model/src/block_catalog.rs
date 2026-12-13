use crate::bake::BlockModels;
use crate::block_build::build_one;
use crate::catalog_failure::CatalogFailure;
use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_mesh_block::block::BlockInfo;
use mcrs_minecraft_mesh_format::pack::MAX_SPRITES;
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
    catalog
        .failures
        .extend(models.finish().into_iter().map(CatalogFailure::Content));
    if catalog.sprites.len() > MAX_SPRITES {
        catalog.failures.push(CatalogFailure::TooManySprites {
            count: catalog.sprites.len(),
            max: MAX_SPRITES,
        });
    }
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

    #[test]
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

    mod exhaustive {
        use super::*;
        use mcrs_minecraft_item_model::item_model_bake::bake_all;

        #[test]
        fn every_item_bakes_after_every_block_state() {
            let (pack, definitions) = (ResourceSet::corpus(), corpus());
            let mut catalog = empty();
            let states: Vec<u16> = (0..definitions.state_count() as u16).collect();
            extend(pack, &mut catalog, definitions, &states);
            bake_all(pack, &mut catalog.sprites).unwrap();
        }
    }
}
