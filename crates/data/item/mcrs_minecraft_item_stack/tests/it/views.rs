use mcrs_minecraft_item_component::Count;
use mcrs_minecraft_item_component::Kind;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_stack::Damage;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::MaxDamage;
use mcrs_minecraft_item_stack::Prototype;
use mcrs_minecraft_item_stack::SavedError;
use mcrs_minecraft_item_stack::StackWithTable;
use mcrs_minecraft_item_stack::Unbreakable;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;

use crate::common::component;
use crate::common::opaque;
use crate::common::with_damage;
use crate::common::with_saved;
use crate::common::with_unbreakable;

fn stone() -> ItemStack {
    ItemStack::new(Kind(0), Count::new(1).expect("one is a count"))
}

#[test]
fn the_views_read_the_patch_before_the_prototype() {
    let table = [Prototype::with_opaque(
        Box::new([]),
        Box::new([
            opaque(DataComponentType::MaxDamage, &NbtTag::Int(250)),
            opaque(DataComponentType::Damage, &NbtTag::Int(0)),
        ]),
    )];
    let prototype_only = stone();
    let view = StackWithTable::new(&prototype_only, &table[..]);
    assert_eq!(Holds::<MaxDamage>::get(&view), Some(MaxDamage(250)));
    assert_eq!(Holds::<Damage>::get(&view), Some(Damage(0)));
    assert_eq!(Holds::<Unbreakable>::get(&view), None);

    let template = with_unbreakable(with_saved(
        with_damage(prototype_only.into_template(), 7),
        DataComponentType::MaxDamage,
        &NbtTag::Int(1561),
    ));
    let patched = ItemStack::normalize(template, &table[..]);
    let view = StackWithTable::new(&patched, &table[..]);
    assert_eq!(Holds::<MaxDamage>::get(&view), Some(MaxDamage(1561)));
    assert_eq!(Holds::<Damage>::get(&view), Some(Damage(7)));
    assert_eq!(Holds::<Unbreakable>::get(&view), Some(Unbreakable));
}

#[test]
fn a_damage_written_by_set_typed_is_read_back_and_a_negative_one_is_refused() {
    let table = [Prototype::new(Box::new([]))];
    let written = stone()
        .set_typed(Damage(7), &NoNames, &table[..])
        .expect("a damage in range has a saved form");
    let view = StackWithTable::new(&written, &table[..]);
    assert_eq!(Holds::<Damage>::get(&view), Some(Damage(7)));
    assert_eq!(
        stone()
            .set_typed(Damage(-1), &NoNames, &table[..])
            .map(|_| ()),
        Err(SavedError::BadShapedValue(component(
            DataComponentType::Damage
        )))
    );
}

#[test]
fn an_unbreakable_view_reads_a_unit_and_no_other_value() {
    let table = [Prototype::new(Box::new([]))];
    let unit = with_unbreakable(stone().into_template());
    let unit = ItemStack::normalize(unit, &table[..]);
    assert_eq!(
        Holds::<Unbreakable>::get(&StackWithTable::new(&unit, &table[..])),
        Some(Unbreakable)
    );
    let saved = NbtTag::Compound(NbtCompound::default());
    assert_eq!(
        Holds::<Damage>::get(&StackWithTable::new(
            &ItemStack::normalize(
                with_saved(
                    stone().into_template(),
                    DataComponentType::Unbreakable,
                    &saved
                ),
                &table[..],
            ),
            &table[..],
        )),
        None
    );
}

#[test]
fn stk_pat_004_a_removal_of_a_byte_type_without_a_prototype_value_is_dropped() {
    let table = [
        Prototype::with_opaque(
            Box::new([]),
            Box::new([opaque(DataComponentType::Damage, &NbtTag::Int(0))]),
        ),
        Prototype::new(Box::new([])),
    ];
    let removal = |kind: u16| {
        let template = crate::common::without(
            ItemStack::new(Kind(kind), Count::new(1).expect("one is a count")).into_template(),
            DataComponentType::Damage,
        );
        ItemStack::normalize(template, &table[..])
    };
    assert_eq!(removal(0).patch().len(), 1);
    assert!(removal(1).patch().is_empty());
}
