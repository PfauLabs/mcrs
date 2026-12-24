use mcrs_minecraft_block_entity::GeneratedBlockEntity;
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_block_predicate::provider::Holder;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::{RegistryValue, ResourceLocationBuf};
use mcrs_minecraft_world_preset::dimension::StructureGeneration;
use mcrs_minecraft_worldgen_feature::pool::{PoolElement, TemplatePool};
use mcrs_minecraft_worldgen_feature::proto::{Feature, PlacedFeature};
use mcrs_minecraft_worldgen_feature::template::{FrozenPalette, FrozenTemplate, TemplateError};
use mcrs_minecraft_worldgen_structure::Structure;
use std::collections::BTreeSet;
use thiserror::Error;

#[derive(Debug, Error)]
#[error("the registries hold no {registry}")]
pub struct MissingColumn {
    pub registry: &'static str,
}

fn column<T: RegistryValue + Send + Sync + 'static>(
    registries: &Registries,
) -> Result<&[T], MissingColumn> {
    registries
        .registry::<T>()
        .map(|registry| &registry.values()[..])
        .ok_or(MissingColumn {
            registry: std::any::type_name::<T>(),
        })
}

pub fn named_templates(
    registries: &Registries,
    structures: StructureGeneration,
) -> Result<BTreeSet<ResourceLocationBuf>, MissingColumn> {
    let mut names = TemplateNames::default();
    for feature in column::<Feature>(registries)? {
        names.visit_feature(feature);
    }
    for placed in column::<PlacedFeature>(registries)? {
        names.visit_placed_feature(placed);
    }
    if structures == StructureGeneration::Off {
        return Ok(names.0);
    }
    for structure in column::<Structure>(registries)? {
        names.visit_structure(structure);
    }
    for pool in column::<TemplatePool>(registries)? {
        names.visit_template_pool(pool);
    }
    Ok(names.0)
}

#[derive(Default)]
struct TemplateNames(BTreeSet<ResourceLocationBuf>);

impl TemplateNames {
    fn visit_structure(&mut self, structure: &Structure) {
        self.0
            .extend(structure.templates().iter().map(|name| name.to_buf()));
    }

    fn visit_feature(&mut self, feature: &Feature) {
        self.0.extend(feature.templates().cloned());
        feature.visit_placed_features(&mut |holder| {
            if let Holder::Inline(placed) = holder {
                self.visit_placed_feature(placed);
            }
        });
    }

    fn visit_placed_feature(&mut self, placed: &PlacedFeature) {
        if let Holder::Inline(feature) = &placed.feature {
            self.visit_feature(feature);
        }
    }

    fn visit_template_pool(&mut self, pool: &TemplatePool) {
        for entry in &pool.elements {
            self.visit_pool_element(&entry.element);
        }
    }

    fn visit_pool_element(&mut self, element: &PoolElement) {
        match element {
            PoolElement::Single(single) | PoolElement::LegacySingle(single) => {
                self.0.insert(single.location.clone());
            }
            PoolElement::List { elements, .. } => {
                for element in elements {
                    self.visit_pool_element(element);
                }
            }
            PoolElement::Feature { feature, .. } => {
                if let Holder::Inline(placed) = feature {
                    self.visit_placed_feature(placed);
                }
            }
            PoolElement::Empty {} => {}
        }
    }
}

pub(crate) fn check_block_entity_ids(
    location: &ResourceLocationBuf,
    template: &FrozenTemplate,
) -> Result<(), TemplateError> {
    for (block, nbt) in template.palettes.iter().flat_map(FrozenPalette::iter) {
        let Some(nbt) = nbt else { continue };
        let id = nbt.get_string("id");
        if id.is_some_and(|id| {
            GeneratedBlockEntity::kind_of(id).is_some()
                || id == BlockEntityType::Jigsaw.as_static_str()
                || id == BlockEntityType::StructureBlock.as_static_str()
        }) {
            continue;
        }
        return Err(TemplateError::UnmodelledBlockEntity {
            id: location.clone(),
            pos: block.pos.map(i32::from),
            block_entity: id.map(str::to_owned),
        });
    }
    Ok(())
}
