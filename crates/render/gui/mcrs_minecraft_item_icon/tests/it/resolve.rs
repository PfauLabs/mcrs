use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component::UndecodedWireValue;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_icon::{Durability, StackOverlay};
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_stack::Damage;
use mcrs_minecraft_item_stack::ItemStack;

use crate::corpus::TABLE;
use crate::corpus::{icon, stack, view};

#[test]
fn item_stacks_resolve_against_the_corpus() {
    an_overlay_carries_the_count_and_the_durability();
    a_firework_star_tints_only_its_overlay();
    an_icon_is_dynamic_only_when_its_model_reads_the_holder_or_the_time();
}

fn an_overlay_carries_the_count_and_the_durability() {
    let pick = stack("diamond_pickaxe", 1)
        .set_typed(Damage(100), &NoNames, &*TABLE)
        .expect("a value in range");
    assert_eq!(
        StackOverlay::of(view(&pick)),
        StackOverlay {
            count: 1,
            durability: Some(Durability {
                damage: 100,
                max_damage: 1561
            })
        }
    );
    assert_eq!(
        StackOverlay::of(view(&stack("stone", 17))),
        StackOverlay {
            count: 17,
            durability: None
        }
    );
}

fn a_firework_star_tints_only_its_overlay() {
    let mut explosion = vec![0, 3];
    for color in [0x112233_i32, 0x445566, 0x778899] {
        explosion.extend(color.to_be_bytes());
    }
    explosion.extend([0, 0, 0]);
    let mut template = stack("firework_star", 1).into_template();
    template.put_entry(PatchEntry::UndecodedWire(UndecodedWireValue::new(
        ComponentType(DataComponentType::FireworkExplosion.id().number()),
        None,
        explosion,
    )));
    let star = ItemStack::normalize(template, &*TABLE);
    let tints: Vec<[u32; 4]> = icon(&star).layers().map(|layer| layer.tints).collect();
    assert_eq!(
        tints,
        [[0xFFFF_FFFF, 0xFF44_5566, 0xFFFF_FFFF, 0xFFFF_FFFF]],
        "the star keeps its constant white base, tints its overlay with the mean colour and leaves the free tints white"
    );
}

fn an_icon_is_dynamic_only_when_its_model_reads_the_holder_or_the_time() {
    for (item, dynamic) in [
        ("stone", false),
        ("stick", false),
        ("diamond_pickaxe", false),
        ("clock", true),
        ("compass", true),
        ("bow", true),
    ] {
        assert_eq!(icon(&stack(item, 1)).is_dynamic(), dynamic, "{item}");
    }
}
