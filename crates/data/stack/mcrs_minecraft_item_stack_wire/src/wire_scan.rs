use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::ShapeTable;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_nbt::Budget;

use crate::WireError;
use crate::prefixed_value::prefixed_value;
use crate::var_int::length;
use crate::var_int::read_var_int;
use crate::wire::Entries;
use crate::wire::STACK_LEVEL;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WireHead {
    pub count: i32,
    pub item: i32,
}

impl WireHead {
    pub(crate) fn kind(self) -> Option<Kind> {
        if self.count <= 0 {
            return None;
        }
        u16::try_from(self.item).ok().map(Kind)
    }
}

pub(crate) fn scan_stack(
    input: &mut &[u8],
    entries: Entries,
    budget: &mut Budget,
) -> Result<WireHead, WireError> {
    let head = read_head(input)?;
    if head.count > 0 {
        scan_patch(&SHAPES, input, entries, &mut |_, _| {}, &mut |_| {}, budget)?;
    }
    Ok(head)
}

pub fn scan_wire<'a>(
    table: &ShapeTable<'_>,
    input: &mut &'a [u8],
    added: &mut impl FnMut(ComponentType, &'a [u8]),
    removed: &mut impl FnMut(ComponentType),
    budget: &mut Budget,
) -> Result<WireHead, WireError> {
    let head = read_head(input)?;
    if head.count > 0 {
        scan_patch(table, input, Entries::Bare, added, removed, budget)?;
    }
    Ok(head)
}

pub(crate) fn read_head(input: &mut &[u8]) -> Result<WireHead, WireError> {
    let count = read_var_int(input, WireError::of_frame)?;
    if count <= 0 {
        return Ok(WireHead { count, item: 0 });
    }
    let item = read_var_int(input, WireError::of_frame)?;
    Ok(WireHead { count, item })
}

pub(crate) fn scan_patch<'a>(
    table: &ShapeTable<'_>,
    input: &mut &'a [u8],
    entries: Entries,
    added: &mut impl FnMut(ComponentType, &'a [u8]),
    removed: &mut impl FnMut(ComponentType),
    budget: &mut Budget,
) -> Result<(), WireError> {
    let value_level = STACK_LEVEL + 2;
    let values = length(input)?;
    let removals = length(input)?;
    for _ in 0..values {
        let component = read_type(table, input)?;
        let mut check = |value: &mut &'a [u8]| {
            table
                .check(component, value, value_level, budget)
                .map_err(WireError::of_shape)
        };
        let value = match entries {
            Entries::Bare => check(input)?,
            Entries::LengthPrefixed => prefixed_value(input, component, check)?,
        };
        added(component, value);
    }
    for _ in 0..removals {
        removed(read_type(table, input)?);
    }
    Ok(())
}

pub(crate) fn read_type(
    table: &ShapeTable<'_>,
    input: &mut &[u8],
) -> Result<ComponentType, WireError> {
    let raw = read_var_int(input, WireError::of_frame)?;
    u16::try_from(raw)
        .ok()
        .map(ComponentType)
        .filter(|component| table.component_root(*component).is_some())
        .ok_or(WireError::UnknownComponentType(raw))
}
