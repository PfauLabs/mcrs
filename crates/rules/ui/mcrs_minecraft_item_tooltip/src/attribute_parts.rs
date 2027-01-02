use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_item_equipment::AttributeModifier;
use mcrs_minecraft_item_equipment::AttributeModifiers;
use mcrs_minecraft_item_equipment::ModifierDisplay;
use mcrs_minecraft_item_equipment::SlotGroup;
use mcrs_minecraft_text::Color;
use mcrs_minecraft_text::Style;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_text::TranslateArg;
use serde::Deserialize;

use crate::AttackBases;

#[derive(Clone, Copy)]
enum Change {
    Increase,
    Decrease,
}

pub(crate) fn attribute_parts(
    modifiers: AttributeModifiers<'_>,
    attack: AttackBases,
    parts: &mut Vec<Text>,
) {
    for group in SlotGroup::ALL {
        let mut shown = modifiers
            .iter()
            .filter(|modifier| modifier.slot == group)
            .filter(|modifier| modifier.display != ModifierDisplay::Hidden)
            .peekable();
        if shown.peek().is_some() {
            parts.push(Text::default());
            let header = format!("item.modifiers.{}", group.name());
            parts.push(Text::translate(header, Vec::new()).styled(Style::new().color(Color::GRAY)));
        }
        for modifier in shown {
            if let ModifierDisplay::Override(tape) = modifier.display {
                parts.extend(Text::deserialize(tape).ok());
            } else {
                parts.extend(default_part(&modifier, attack));
            }
        }
    }
}

fn default_part(modifier: &AttributeModifier<'_>, attack: AttackBases) -> Option<Text> {
    let attribute = Attribute::from_protocol_id(modifier.attribute.number())?;
    let base = base_value(modifier, attack);
    let value = modifier.amount + base.unwrap_or(0.0);
    let shown = shown_number(value, modifier.operation, attribute);
    let operation = u8::from(modifier.operation);
    let name = Text::translate(
        format!("attribute.name.{}", attribute.location().path()),
        Vec::new(),
    );
    if base.is_some() {
        let equals = line("equals", operation, shown, name);
        return Some(
            Text::plain(" ")
                .styled(Style::new().color(Color::DARK_GREEN))
                .child(equals),
        );
    }
    let (kind, number, change) = if value > 0.0 {
        ("plus", shown, Change::Increase)
    } else if value < 0.0 {
        ("take", -shown, Change::Decrease)
    } else {
        return None;
    };
    Some(
        line(kind, operation, number, name)
            .styled(Style::new().color(change_color(attribute, change))),
    )
}

fn line(kind: &str, operation: u8, number: f64, name: Text) -> Text {
    Text::translate_args(
        format!("attribute.modifier.{kind}.{operation}"),
        vec![
            TranslateArg::Text(Text::plain(decimal(number))),
            TranslateArg::Text(name),
        ],
    )
}

fn base_value(modifier: &AttributeModifier<'_>, attack: AttackBases) -> Option<f64> {
    let id = modifier.id;
    if id.namespace() != "minecraft" {
        return None;
    }
    match id.path() {
        "base_attack_damage" => Some(attack.attack_damage),
        "base_attack_speed" => Some(attack.attack_speed),
        _ => None,
    }
}

fn shown_number(value: f64, operation: ModifierOperation, attribute: Attribute) -> f64 {
    match operation {
        ModifierOperation::AddMultipliedBase | ModifierOperation::AddMultipliedTotal => {
            value * 100.0
        }
        ModifierOperation::AddValue if attribute == Attribute::KnockbackResistance => value * 10.0,
        ModifierOperation::AddValue => value,
    }
}

fn change_color(attribute: Attribute, change: Change) -> Color {
    match (attribute, change) {
        (Attribute::BurningTime | Attribute::FallDamageMultiplier, Change::Increase) => Color::RED,
        (Attribute::BurningTime | Attribute::FallDamageMultiplier, Change::Decrease) => Color::BLUE,
        (
            Attribute::Gravity
            | Attribute::Scale
            | Attribute::WaypointTransmitRange
            | Attribute::WaypointReceiveRange,
            _,
        ) => Color::GRAY,
        (_, Change::Increase) => Color::BLUE,
        (_, Change::Decrease) => Color::RED,
    }
}

pub(crate) fn decimal(value: f64) -> String {
    let mut text = format!("{value:.2}");
    let kept = text.trim_end_matches('0').trim_end_matches('.').len();
    text.truncate(kept);
    if text == "-0" {
        text.clear();
        text.push('0');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shown_number_has_at_most_two_digits_and_no_trailing_zero() {
        let cases: [(f64, &str); 9] = [
            (6.0, "6"),
            (4.0 - 2.400_000_095_367_431_6, "1.6"),
            (0.1, "0.1"),
            (12.345_6, "12.35"),
            (-0.5, "-0.5"),
            (-0.001, "0"),
            (1_000_000.0, "1000000"),
            (0.07, "0.07"),
            (1e18, "1000000000000000000"),
        ];
        for (value, text) in cases {
            assert_eq!(decimal(value), text, "{value}");
        }
    }
}
