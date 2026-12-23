#![expect(
    clippy::unwrap_used,
    reason = "test support reports a failure by panicking"
)]

use std::sync::LazyLock;

use bevy::app::Plugins;
use bevy::prelude::{App, World};

use mcrs_minecraft_font::{ClientLanguage, Font, FontOptions};
use mcrs_minecraft_gui_atlas::StitchRequests;
use mcrs_minecraft_gui_atlas::inflate_zip;
use mcrs_minecraft_gui_atlas::{GuiAtlasParts, build_gui_atlas};
use mcrs_minecraft_gui_geometry::GuiExtent;
use mcrs_minecraft_item_model::item_model_bake::{ItemModels, bake_all};
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_registry_fixtures::test_item_table;
use mcrs_minecraft_resource_set::atlas::SpriteRegistry;
use mcrs_minecraft_resource_set::resource_set::ResourceSet;
use mcrs_minecraft_resource_set::sprite_atlas::SpriteLimits;

pub static ATLAS: LazyLock<GuiAtlasParts> = LazyLock::new(|| gui_atlas(&StitchRequests::default()));

pub static TABLE: LazyLock<ItemTable> = LazyLock::new(test_item_table);

pub static MODELS: LazyLock<ItemModels> = LazyLock::new(|| {
    let pack = ResourceSet::corpus().unwrap();
    let mut sprites = SpriteRegistry::default();
    sprites.load_atlases(pack, SpriteLimits::default());
    let baked = bake_all(pack, &mut sprites).unwrap();
    assert!(baked.problems.is_empty(), "{:?}", baked.problems);
    baked.models
});

pub const GUI: GuiExtent = GuiExtent::new(427, 240);

#[must_use]
pub fn gui_atlas(requests: &StitchRequests) -> GuiAtlasParts {
    build_gui_atlas(
        ResourceSet::corpus().unwrap().files(),
        corpus_font(),
        requests,
        2048,
    )
}

#[must_use]
pub fn stitch_requests_of<Marker>(plugins: impl Plugins<Marker>) -> StitchRequests {
    let mut app = App::new();
    app.add_plugins(plugins);
    app.world_mut()
        .remove_resource::<StitchRequests>()
        .unwrap_or_default()
}

#[must_use]
pub fn atlas_for<Marker>(plugins: impl Plugins<Marker>) -> GuiAtlasParts {
    gui_atlas(&stitch_requests_of(plugins))
}

#[must_use]
pub fn corpus_font() -> &'static Font {
    static FONT: LazyLock<Font> = LazyLock::new(|| {
        Font::load(
            ResourceSet::corpus().unwrap().files(),
            FontOptions::default(),
            inflate_zip,
        )
        .unwrap()
        .font
    });
    &FONT
}

#[must_use]
pub fn corpus_language() -> &'static ClientLanguage {
    static LANGUAGE: LazyLock<ClientLanguage> = LazyLock::new(|| {
        ClientLanguage::load(ResourceSet::corpus().unwrap().files())
            .unwrap()
            .language
    });
    &LANGUAGE
}

pub fn insert_gui_assets(world: &mut World, atlas: &GuiAtlasParts) {
    world.insert_resource(atlas.layout.clone());
    world.insert_resource(corpus_font().clone());
}
