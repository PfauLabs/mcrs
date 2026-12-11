use mcrs_minecraft_enchantment::Enchantments;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_shape::Leaf;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::ValueView;
use mcrs_minecraft_item_shape::Values;
use mcrs_minecraft_item_stack::Damage;
use mcrs_minecraft_item_stack::MaxDamage;
use mcrs_minecraft_item_stack::MaxStackSize;
use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_item_stack::Unbreakable;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_item_table::StackView;
use mcrs_minecraft_item_table::StackWithTable;

use crate::item_model_asset::ChargeType;

type TableView<'a> = StackWithTable<'a, ItemTable>;

pub trait ModelStackExt {
    fn has(&self, kind: DataComponentType) -> bool;

    fn has_non_default(&self, kind: DataComponentType) -> bool;

    fn max_stack_size(&self) -> f32;

    fn max_damage(&self) -> i32;

    fn damage_value(&self) -> i32;

    fn is_damaged(&self) -> bool;

    fn next_damage_will_break(&self) -> bool;

    fn has_foil(&self) -> bool;

    fn bundle_weight(&self) -> f32;

    fn charge_type(&self) -> ChargeType;
}

impl ModelStackExt for TableView<'_> {
    fn has(&self, kind: DataComponentType) -> bool {
        match patch_entry(self, kind) {
            Some(PatchEntry::Removal(_)) => false,
            Some(PatchEntry::Value(_) | PatchEntry::Unknown(_)) => true,
            None => Values::value(self, ComponentType(kind.id().number())).is_some(),
        }
    }

    fn has_non_default(&self, kind: DataComponentType) -> bool {
        match patch_entry(self, kind) {
            Some(PatchEntry::Value(_) | PatchEntry::Unknown(_)) => true,
            Some(PatchEntry::Removal(_)) | None => false,
        }
    }

    fn max_stack_size(&self) -> f32 {
        let max: Option<MaxStackSize> = mcrs_minecraft_item_shape::Holds::get(self);
        max.map_or(1.0, |max| max.0 as f32)
    }

    fn max_damage(&self) -> i32 {
        let max: Option<MaxDamage> = mcrs_minecraft_item_shape::Holds::get(self);
        max.map_or(0, |max| max.0)
    }

    fn damage_value(&self) -> i32 {
        let held: Option<Damage> = mcrs_minecraft_item_shape::Holds::get(self);
        let damage = held.map_or(0, |damage| damage.0);
        damage.min(self.max_damage()).max(0)
    }

    fn is_damaged(&self) -> bool {
        is_damageable(self) && self.damage_value() > 0
    }

    fn next_damage_will_break(&self) -> bool {
        is_damageable(self) && self.damage_value() >= self.max_damage().saturating_sub(1)
    }

    fn has_foil(&self) -> bool {
        let glint = Values::value(self, component(DataComponentType::EnchantmentGlintOverride));
        if let Some(Ok(ValueView::Leaf(Leaf::Bool(foil)))) = glint.map(ValueView::of) {
            return foil;
        }
        if is_item(self, Item::Compass) && self.has(DataComponentType::LodestoneTracker) {
            return true;
        }
        let held: Option<Enchantments<'_>> = mcrs_minecraft_item_shape::Holds::get(self);
        held.is_some_and(|enchantments| !enchantments.is_empty())
    }

    fn bundle_weight(&self) -> f32 {
        stacks(self, DataComponentType::BundleContents)
            .map(|child| {
                let weight = if child.has(DataComponentType::BundleContents) {
                    child.bundle_weight() + 1.0 / 16.0
                } else if has_bees(&child) {
                    1.0
                } else {
                    1.0 / child.max_stack_size()
                };
                child.count() as f32 * weight
            })
            .sum()
    }

    fn charge_type(&self) -> ChargeType {
        let mut projectiles = stacks(self, DataComponentType::ChargedProjectiles).peekable();
        if projectiles.peek().is_none() {
            ChargeType::None
        } else if projectiles.any(|projectile| is_item(&projectile, Item::FireworkRocket)) {
            ChargeType::Rocket
        } else {
            ChargeType::Arrow
        }
    }
}

fn component(kind: DataComponentType) -> ComponentType {
    ComponentType(kind.id().number())
}

fn stacks<'v>(
    view: &'v TableView<'_>,
    kind: DataComponentType,
) -> impl Iterator<Item = TableView<'v>> + 'v {
    let table = view.table();
    let elements = match Values::value(view, component(kind)).map(ValueView::of) {
        Some(Ok(ValueView::Elements(elements))) => Some(elements),
        _ => None,
    };
    elements
        .into_iter()
        .flatten()
        .filter_map(move |element| match ValueView::of(element.ok()?) {
            Ok(ValueView::Stack(stack)) => TableView::of_stored(stack, table),
            _ => None,
        })
}

fn has_bees(view: &TableView<'_>) -> bool {
    match Values::value(view, component(DataComponentType::Bees)).map(ValueView::of) {
        Some(Ok(ValueView::Elements(bees))) => bees.len() > 0,
        _ => false,
    }
}

fn is_item(view: &TableView<'_>, item: Item) -> bool {
    view.table().name(NameTable::Item, view.kind().0) == Some(item.location())
}

fn is_damageable(view: &TableView<'_>) -> bool {
    let max: Option<MaxDamage> = mcrs_minecraft_item_shape::Holds::get(view);
    let damage: Option<Damage> = mcrs_minecraft_item_shape::Holds::get(view);
    let unbreakable: Option<Unbreakable> = mcrs_minecraft_item_shape::Holds::get(view);
    max.is_some() && damage.is_some() && unbreakable.is_none()
}

fn patch_entry<'a>(view: &TableView<'a>, kind: DataComponentType) -> Option<&'a PatchEntry> {
    view.patch().iter().find(|entry| match entry {
        PatchEntry::Unknown(value) => value.name.as_location() == kind.location(),
        PatchEntry::Removal(component) => component.0 == kind.id().number(),
        PatchEntry::Value(value) => value.component().0 == kind.id().number(),
    })
}
