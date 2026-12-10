use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_shape::SHAPES;
use mcrs_minecraft_item_shape::SavedSeed;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::Values;
use mcrs_minecraft_item_stack::Damage;
use mcrs_minecraft_item_stack::MaxStackSize;
use mcrs_minecraft_item_stack::Unbreakable;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::tag_deserializer::TagDeserializer;
use mcrs_minecraft_nbt_serde::tag_serializer::to_nbt_tag;
use serde::de::DeserializeSeed;

struct Bytes<'a> {
    component: ComponentType,
    bytes: &'a [u8],
}

impl Values for Bytes<'_> {
    fn value(&self, component: ComponentType) -> Option<ValueRef<'_>> {
        (component == self.component)
            .then(|| ValueRef::new(&SHAPES, component, self.bytes))
            .flatten()
    }
}

fn seeded<T: Typed<'static>>(saved: NbtTag) -> Vec<u8> {
    let mut value = Vec::new();
    let seed = SavedSeed::new(SHAPES, T::TYPE, &NoNames, &mut value).expect("a saved seed");
    seed.deserialize(TagDeserializer(saved))
        .expect("the saved form is valid");
    value
}

#[test]
fn a_typed_value_goes_through_the_seed_and_back_through_holds() {
    let bytes = seeded::<Damage>(to_nbt_tag(&Damage(7)).expect("a saved form"));
    assert_eq!(bytes, [7]);
    let host = Bytes {
        component: Damage::TYPE,
        bytes: &bytes,
    };
    assert_eq!(Holds::<Damage>::get(&host), Some(Damage(7)));
    assert_eq!(Holds::<MaxStackSize>::get(&host), None);

    let bytes = seeded::<MaxStackSize>(to_nbt_tag(&MaxStackSize(16)).expect("a saved form"));
    assert_eq!(bytes, [16]);

    let bytes = seeded::<Unbreakable>(NbtTag::Compound(NbtCompound::new()));
    assert!(bytes.is_empty());
    let host = Bytes {
        component: Unbreakable::TYPE,
        bytes: &bytes,
    };
    assert_eq!(Holds::<Unbreakable>::get(&host), Some(Unbreakable));
}
