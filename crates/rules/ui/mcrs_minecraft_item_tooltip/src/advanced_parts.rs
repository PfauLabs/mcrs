use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

use mcrs_minecraft_item_component::BuiltinKey;
use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::Typed;
use mcrs_minecraft_item_stack::Damage;
use mcrs_minecraft_item_stack::MaxDamage;
use mcrs_minecraft_item_stack::Prototype;
use mcrs_minecraft_item_stack::Prototypes;
use mcrs_minecraft_item_stack::StackView;
use mcrs_minecraft_item_stack::StackWithTable;
use mcrs_minecraft_item_stack::Unbreakable;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_text::Color;
use mcrs_minecraft_text::IntoText;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_text::TranslateArg;

use crate::visible::Visible;

pub(crate) fn advanced_parts<N: NameLookup>(visible: &Visible<'_, N>, parts: &mut Vec<Text>) {
    if visible.shows(Damage::TYPE) {
        parts.extend(durability_part(visible.view));
    }
    let view = visible.view;
    if let Some(item) = view.table().name(NameTable::Item, view.kind().0) {
        parts.push(Text::text(item.to_string()).color(Color::DARK_GRAY));
    }
    let components = effective_components(view);
    if components > 0 {
        let count = i64::try_from(components).unwrap_or(i64::MAX);
        let part = Text::translate_args("item.components", vec![TranslateArg::from(count)]);
        parts.push(part.color(Color::DARK_GRAY));
    }
}

fn durability_part(view: StackWithTable<'_, ItemTable>) -> Option<Text> {
    let max: Option<MaxDamage> = mcrs_minecraft_item_shape::Holds::get(&view);
    let held: Option<Damage> = mcrs_minecraft_item_shape::Holds::get(&view);
    let unbreakable: Option<Unbreakable> = mcrs_minecraft_item_shape::Holds::get(&view);
    let (MaxDamage(max_damage), Damage(damage)) = (max?, held?);
    if unbreakable.is_some() {
        return None;
    }
    let damage = damage.clamp(0, max_damage.max(0));
    if damage <= 0 {
        return None;
    }
    Some(Text::translate_args(
        "item.durability",
        vec![
            TranslateArg::from(max_damage.saturating_sub(damage)),
            TranslateArg::from(max_damage),
        ],
    ))
}

fn effective_components(view: StackWithTable<'_, ItemTable>) -> usize {
    let prototype = view.table().prototype(view.kind());
    let in_prototype = |key: BuiltinKey| prototype.is_some_and(|prototype| prototype.contains(key));
    let in_opaque = |component: ComponentType| {
        prototype.is_some_and(|prototype| prototype.opaque_value(component).is_some())
    };
    let prototype_components = prototype.map_or(0, Prototype::len);
    view.patch()
        .iter()
        .fold(prototype_components, |count, entry| {
            let typed_in_prototype = match entry {
                PatchEntry::UndecodedWire(value) => Some(in_opaque(value.component())),
                PatchEntry::UndecodedRemoval(component) => Some(in_opaque(*component)),
                _ => entry.builtin_key().map(in_prototype),
            };
            match (entry, typed_in_prototype) {
                (PatchEntry::Removal(_) | PatchEntry::UndecodedRemoval(_), Some(false)) => count,
                (PatchEntry::Removal(_) | PatchEntry::UndecodedRemoval(_), _) => {
                    count.saturating_sub(1)
                }
                (_, Some(true)) => count,
                _ => count.saturating_add(1),
            }
        })
}
