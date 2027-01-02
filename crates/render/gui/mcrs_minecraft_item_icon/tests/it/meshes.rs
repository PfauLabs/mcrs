use std::num::NonZeroU8;

use glam::Vec3;
use mcrs_minecraft_enchantment::EnchantmentLevel;
use mcrs_minecraft_gui_fixtures::gui_test_assets::MODELS;
use mcrs_minecraft_item_icon::{GuiVertex, IconLayer, ItemIcon};
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_stack_fixtures::enchanted;
use mcrs_minecraft_model_file::model_file::GuiLight;
use mcrs_minecraft_resource_id::Id;

use crate::caps::{
    an_item_model_over_the_caps_is_listed, no_vanilla_item_model_exceeds_the_caps_of_an_icon,
};
use crate::corpus::TABLE;
use crate::corpus::{MESHES, icon, stack};
use crate::resolve::item_stacks_resolve_against_the_corpus;

fn near(a: Vec3, b: [f32; 3]) -> bool {
    a.abs_diff_eq(Vec3::from(b), 1e-4)
}

fn only_layer(icon: &ItemIcon) -> IconLayer {
    let layers: Vec<IconLayer> = icon.layers().copied().collect();
    let [layer]: [IconLayer; 1] = layers.try_into().expect("the icon has one layer");
    layer
}

fn gui_light(layer: IconLayer) -> GuiLight {
    MODELS
        .model(layer.model)
        .expect("every model of an icon is baked")
        .gui_light
}

fn vertices(layer: IconLayer) -> Vec<[GuiVertex; 4]> {
    MESHES
        .get(layer.model)
        .expect("every model of an icon has a mesh")
        .iter()
        .map(|quad| quad.tinted(&layer.tints))
        .collect()
}

fn facing(quad: &[GuiVertex; 4]) -> Vec3 {
    let [first, second, third, _] = quad.map(|vertex| Vec3::from(vertex.pos));
    (third - first).cross(second - first).normalize()
}

#[test]
fn item_icons_resolve_draw_and_stay_within_the_caps_on_the_corpus() {
    a_block_item_shows_its_top_north_and_east_faces_lit_from_the_side();
    a_flat_item_is_drawn_at_sprite_colour_and_glints_when_enchanted();
    item_stacks_resolve_against_the_corpus();
    no_vanilla_item_model_exceeds_the_caps_of_an_icon();
    an_item_model_over_the_caps_is_listed();
}

fn a_block_item_shows_its_top_north_and_east_faces_lit_from_the_side() {
    let stone = icon(&stack("stone", 1));
    assert_eq!(gui_light(only_layer(&stone)), GuiLight::Side);
    assert!(!stone.foil());
    let quads = vertices(only_layer(&stone));
    assert_eq!(quads.len(), 6);
    assert!(
        quads
            .iter()
            .flatten()
            .all(|v| v.sprite & GuiVertex::ITEM_ATLAS_BIT == 0),
        "a block texture is in the block atlas"
    );
    let front: Vec<Vec3> = quads.iter().map(facing).filter(|n| n.z > 0.0).collect();
    assert_eq!(front.len(), 3, "{front:?}");
    for (normal, brightness) in [
        ([0.0, -0.8660254, 0.5], 255),
        ([0.7071066, 0.3535534, 0.6123725], 102),
        ([-0.7071069, 0.3535533, 0.6123724], 166),
    ] {
        let quad = quads
            .iter()
            .find(|quad| near(facing(quad), normal))
            .expect("the stone shows a face with each listed normal");
        assert!(
            quad.iter()
                .all(|v| v.color == [brightness, brightness, brightness, 255])
        );
    }
    let all: Vec<Vec3> = quads.iter().flatten().map(|v| Vec3::from(v.pos)).collect();
    assert!(
        all.iter().any(|p| near(*p, [15.071068, 3.6698732, 2.5])),
        "{all:?}"
    );
    assert!(all.iter().any(|p| near(*p, [0.9289322, 3.6698723, 2.5])));
}

fn a_flat_item_is_drawn_at_sprite_colour_and_glints_when_enchanted() {
    let stick = icon(&stack("stick", 1));
    assert_eq!(gui_light(only_layer(&stick)), GuiLight::Front);
    let quads = vertices(only_layer(&stick));
    let front = quads
        .iter()
        .find(|quad| near(facing(quad), [0.0, 0.0, 1.0]))
        .expect("a front face");
    assert!(front.iter().all(|v| v.color == [255; 4]));
    assert!(
        front
            .iter()
            .all(|v| (0.0..=16.0).contains(&v.pos[0]) && (0.0..=16.0).contains(&v.pos[1]))
    );
    assert!(quads.iter().flatten().all(|v| v.sprite == front[0].sprite));
    assert_ne!(
        front[0].sprite & GuiVertex::ITEM_ATLAS_BIT,
        0,
        "an item texture is in the item atlas"
    );
    assert!(!stick.foil());

    let levels = [EnchantmentLevel {
        enchantment: Id::checked(0, 1).expect("an id"),
        level: NonZeroU8::MIN,
    }];
    let sharp = icon(
        &enchanted(stack("stick", 1), &levels, &NoNames, &*TABLE).expect("sorted levels in range"),
    );
    assert!(sharp.foil());
    assert_ne!(sharp, stick, "a glint draws differently");
}
