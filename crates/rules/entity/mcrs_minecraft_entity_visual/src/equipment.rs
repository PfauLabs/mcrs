use mcrs_minecraft_item_equipment::EquipmentSlot;
use mcrs_minecraft_item_equipment::Equippable;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_shape::ValueRef;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_registries::WireId;
use mcrs_minecraft_resource::ResourceLocation;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EquippableAsset<'a> {
    None,
    Patched(ResourceLocation<'a>),
    ItemDefault(WireId<Item>),
}

#[cfg_attr(
    feature = "bevy",
    derive(bevy_ecs::component::Component),
    component(immutable)
)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Equipment {
    slots: [Option<ItemTemplate>; EquipmentSlot::ALL.len()],
}

impl Equipment {
    pub fn set(&mut self, slot: EquipmentSlot, stack: Option<ItemTemplate>) {
        if let Some(held) = self.slots.get_mut(slot as usize) {
            *held = stack;
        }
    }

    #[must_use]
    pub fn get(&self, slot: EquipmentSlot) -> Option<&ItemTemplate> {
        self.slots.get(slot as usize).and_then(Option::as_ref)
    }

    #[must_use]
    pub fn is_saddled(&self) -> bool {
        self.get(EquipmentSlot::Saddle).is_some()
    }

    #[must_use]
    pub fn asset(&self, slot: EquipmentSlot) -> EquippableAsset<'_> {
        let Some(stack) = self.get(slot) else {
            return EquippableAsset::None;
        };
        let entry = stack.patch().iter().find(|entry| match entry {
            PatchEntry::Value(value) => value.component() == Equippable::TYPE,
            PatchEntry::Removal(component) => *component == Equippable::TYPE,
            PatchEntry::Unknown(_) => false,
        });
        match entry {
            Some(PatchEntry::Value(value)) => {
                ValueRef::new(&SHAPES, Equippable::TYPE, value.bytes())
                    .and_then(Equippable::read)
                    .and_then(|equippable| equippable.asset_id)
                    .map_or(EquippableAsset::None, EquippableAsset::Patched)
            }
            Some(_) => EquippableAsset::None,
            None => EquippableAsset::ItemDefault(WireId::new(stack.kind.0)),
        }
    }
}
