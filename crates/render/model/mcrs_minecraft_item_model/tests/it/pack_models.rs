use mcrs_minecraft_item_model::item_model_bake::BakedNode;
use mcrs_minecraft_item_model::item_model_bake::{ItemModels, bake_all};
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_set::atlas::SpriteRegistry;
use mcrs_minecraft_resource_set::resource_set::ResourceSet;
use mcrs_minecraft_resource_set::sprite_atlas::SpriteLimits;

pub fn pack_models(pack: &ResourceSet) -> ItemModels {
    let mut sprites = SpriteRegistry::default();
    sprites.load_atlases(pack, SpriteLimits::default());
    let baked = bake_all(pack, &mut sprites).unwrap();
    assert!(baked.problems.is_empty(), "{:?}", baked.problems);
    baked.models
}

pub fn node<'a>(models: &'a ItemModels, id: &str) -> &'a BakedNode {
    let id = ResourceLocation::read(id).unwrap();
    models.by_id.get(&id).unwrap_or(&models.missing)
}
