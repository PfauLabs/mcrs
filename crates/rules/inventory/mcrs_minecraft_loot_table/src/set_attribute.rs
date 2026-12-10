use std::borrow::Cow;

use mcrs_minecraft_attribute_key::ModifierOperation;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_item_equipment::AttributeModifier;
use mcrs_minecraft_item_equipment::AttributeModifiers;
use mcrs_minecraft_item_equipment::ModifierDisplay;
use mcrs_minecraft_item_equipment::SlotGroup;
use mcrs_minecraft_item_shape::Holds;
use mcrs_minecraft_item_shape::NoNames;
use mcrs_minecraft_item_stack::StackWithTable;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_loot_condition::{
    ConditionEvaluation, FloatProvider, LootInputs, LootWorld, bounded,
};
use mcrs_minecraft_predicate::PredicateScratch;
use mcrs_minecraft_random::Random;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_resource_id::Id;

use crate::work_stack::WorkStack;

#[derive(Debug, Clone, PartialEq)]
pub struct SetAttribute {
    pub attribute: Id<Attribute>,
    pub id: ResourceLocationBuf,
    pub amount: FloatProvider,
    pub operation: ModifierOperation,
    pub slots: Box<[SlotGroup]>,
}

pub(crate) fn set_attributes<E: Copy, W: LootWorld<E>, R: Random>(
    stack: &mut WorkStack,
    elements: &[SetAttribute],
    replace: bool,
    inputs: LootInputs<'_, '_, E, W>,
    items: &ItemTable,
    random: &mut R,
    scratch: &mut PredicateScratch,
) {
    let written = {
        let view = stack.read().map(|read| StackWithTable::new(read, items));
        let held: Option<AttributeModifiers<'_>> = match (replace, &view) {
            (false, Some(view)) => Holds::get(view),
            _ => None,
        };
        let mut list: Vec<AttributeModifier<'_>> =
            held.iter().flat_map(AttributeModifiers::iter).collect();
        for element in elements {
            let length = i64::try_from(element.slots.len()).unwrap_or(i64::MAX);
            let slot = bounded(random, length)
                .and_then(|index| usize::try_from(index).ok())
                .and_then(|index| element.slots.get(index).copied())
                .unwrap_or_default();
            let amount =
                ConditionEvaluation::new(inputs, random, scratch).read_float(&element.amount);
            let id = element.id.as_location();
            list.retain(|modifier| modifier.attribute != element.attribute || modifier.id != id);
            list.push(AttributeModifier {
                attribute: element.attribute,
                id,
                amount: f64::from(amount),
                operation: element.operation,
                slot,
                display: ModifierDisplay::Default,
            });
        }
        stack.item.as_deref().and_then(|item| {
            item.clone()
                .set_typed(AttributeModifiers::new(&list), &NoNames, items)
                .ok()
        })
    };
    if let Some(written) = written {
        stack.item = Some(Cow::Owned(written));
    }
}
