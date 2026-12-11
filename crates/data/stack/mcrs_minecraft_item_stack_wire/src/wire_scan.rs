use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_nbt::NbtBudget;

use crate::WireError;
use crate::entries::Entries;
use crate::nbt_level::STACK_LEVEL;
use crate::prefixed_value::prefixed_value;
use crate::var_int::length;
use crate::var_int::read_var_int;

#[derive(Clone, Copy)]
pub(crate) struct Head {
    pub(crate) count: i32,
    pub(crate) item: i32,
}

pub(crate) fn scan_stack(input: &mut &[u8], entries: Entries) -> Result<Head, WireError> {
    mcrs_minecraft_nbt::with_nbt_budget(NbtBudget::default(), || {
        scan_budgeted_stack(input, entries)
    })
    .unwrap_or(Err(WireError::QuotaExceeded))
}

fn scan_budgeted_stack(input: &mut &[u8], entries: Entries) -> Result<Head, WireError> {
    let head = read_head(input)?;
    if head.count > 0 {
        scan_patch(input, entries, &mut |_| {}, &mut |_| {})?;
    }
    Ok(head)
}

pub(crate) fn scan_types(
    input: &mut &[u8],
    added: &mut impl FnMut(ComponentType),
    removed: &mut impl FnMut(ComponentType),
) -> Result<(), WireError> {
    mcrs_minecraft_nbt::with_nbt_budget(NbtBudget::default(), || {
        let head = read_head(input)?;
        if head.count > 0 {
            scan_patch(input, Entries::Bare, added, removed)?;
        }
        Ok(())
    })
    .unwrap_or(Err(WireError::QuotaExceeded))
}

pub(crate) fn read_head(input: &mut &[u8]) -> Result<Head, WireError> {
    let count = read_var_int(input, WireError::of_frame)?;
    if count <= 0 {
        return Ok(Head { count, item: 0 });
    }
    let item = read_var_int(input, WireError::of_frame)?;
    Ok(Head { count, item })
}

pub(crate) fn scan_patch(
    input: &mut &[u8],
    entries: Entries,
    added: &mut impl FnMut(ComponentType),
    removed: &mut impl FnMut(ComponentType),
) -> Result<(), WireError> {
    let value_level = STACK_LEVEL + 2;
    let values = length(input)?;
    let removals = length(input)?;
    for _ in 0..values {
        let component = read_type(input)?;
        let check = |value: &mut &[u8]| {
            SHAPES
                .check(component, value, value_level)
                .map(drop)
                .map_err(WireError::of_shape)
        };
        match entries {
            Entries::Bare => check(input)?,
            Entries::LengthPrefixed => prefixed_value(input, component, check)?,
        };
        added(component);
    }
    for _ in 0..removals {
        removed(read_type(input)?);
    }
    Ok(())
}

pub(crate) fn read_type(input: &mut &[u8]) -> Result<ComponentType, WireError> {
    let raw = read_var_int(input, WireError::of_frame)?;
    u16::try_from(raw)
        .ok()
        .map(ComponentType)
        .filter(|component| SHAPES.component_root(*component).is_some())
        .ok_or(WireError::UnknownComponentType(raw))
}
