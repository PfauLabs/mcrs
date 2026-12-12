use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_equipment::PiercingWeapon;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_item_table::StackWithTable;
use mcrs_minecraft_registry_fixtures::test_item_table;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_swing::SwingAnimation;
use mcrs_minecraft_swing::SwingKind;
use mcrs_minecraft_vanilla_swing::AttackAnimation;
use mcrs_minecraft_vanilla_swing::InteractAnimation;

const VALUE_LEVEL: u32 = 3;

fn value(component: DataComponentType, wire: &[u8]) -> Vec<u8> {
    let mut value = Vec::new();
    mcrs_minecraft_item_shape_codec::read_wire(
        &SHAPES,
        ComponentType(component.id().number()),
        &mut &wire[..],
        VALUE_LEVEL,
        &NoNames,
        &mut value,
    )
    .expect("the wire bytes are a value of the type");
    value
}

fn read<'a, T: Typed<'a>>(component: DataComponentType, bytes: &'a [u8]) -> Option<T> {
    T::read(ValueRef::new(
        &SHAPES,
        ComponentType(component.id().number()),
        bytes,
    )?)
}

#[test]
fn the_swing_views_read_the_recorded_samples() {
    let stab = value(DataComponentType::AttackAnimation, &[0x02, 0x0a]);
    assert_eq!(
        read::<AttackAnimation>(DataComponentType::AttackAnimation, &stab),
        Some(AttackAnimation(SwingAnimation {
            kind: SwingKind::Stab,
            duration: 10
        }))
    );
    let default = value(DataComponentType::AttackAnimation, &[0x01, 0x06]);
    assert_eq!(
        read::<AttackAnimation>(DataComponentType::AttackAnimation, &default),
        Some(AttackAnimation(SwingAnimation::default()))
    );
    let none = value(DataComponentType::InteractAnimation, &[0x00, 0x06]);
    assert_eq!(
        read::<InteractAnimation>(DataComponentType::InteractAnimation, &none),
        Some(InteractAnimation(SwingAnimation {
            kind: SwingKind::None,
            duration: 6
        }))
    );
    let piercing = value(DataComponentType::PiercingWeapon, &[0x01, 0x00, 0x00, 0x00]);
    assert_eq!(
        read::<PiercingWeapon>(DataComponentType::PiercingWeapon, &piercing),
        Some(PiercingWeapon)
    );
}

#[test]
fn a_swing_view_gives_none_for_a_value_of_another_shape() {
    let stack_size = value(DataComponentType::MaxStackSize, &[0x10]);
    assert_eq!(
        read::<AttackAnimation>(DataComponentType::MaxStackSize, &stack_size),
        None
    );
    assert_eq!(
        read::<PiercingWeapon>(DataComponentType::MaxStackSize, &stack_size),
        None
    );
}

#[test]
fn the_plainest_item_swings_with_the_default_animations() {
    let table = test_item_table();
    let stick = table
        .id(NameTable::Item, rl!("minecraft:stick"))
        .expect("the item corpus holds the stick");
    let template = ItemTemplate::new(Kind(stick), Count::ONE);
    let stack = StackWithTable::of_template(&template, &table);
    assert_eq!(
        Holds::<AttackAnimation>::get(&stack),
        Some(AttackAnimation(SwingAnimation::default()))
    );
    assert_eq!(
        Holds::<InteractAnimation>::get(&stack),
        Some(InteractAnimation(SwingAnimation::default()))
    );
}
