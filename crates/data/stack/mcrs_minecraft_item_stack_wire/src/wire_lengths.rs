use alloc::vec::Vec;

use mcrs_minecraft_item_shape::ShapeTable;
use mcrs_minecraft_nbt::NbtBudget;

use crate::WireError;
use crate::prefixed_value::prefixed_value;
use crate::var_int::length;
use crate::var_int::put_length;
use crate::var_int::put_var_int;
use crate::var_int::read_var_int;
use crate::wire::STACK_LEVEL;
use crate::wire_scan::read_type;

pub fn strip_lengths(
    table: &ShapeTable<'_>,
    input: &[u8],
    out: &mut Vec<u8>,
) -> Result<(), WireError> {
    mcrs_minecraft_nbt::with_nbt_budget(NbtBudget::default(), || {
        let mut input = input;
        let count = read_var_int(&mut input, WireError::of_frame)?;
        put_var_int(out, count)?;
        if count > 0 {
            let item = read_var_int(&mut input, WireError::of_frame)?;
            put_var_int(out, item)?;
            let values = length(&mut input)?;
            put_length(out, values)?;
            let removals = length(&mut input)?;
            put_length(out, removals)?;
            for _ in 0..values {
                let component = read_type(table, &mut input)?;
                put_var_int(out, i32::from(component.0))?;
                prefixed_value(&mut input, component, |value| {
                    let whole = *value;
                    table
                        .check(component, value, STACK_LEVEL + 2)
                        .map_err(WireError::of_shape)?;
                    let used = whole.len().saturating_sub(value.len());
                    out.extend_from_slice(whole.get(..used).ok_or(WireError::UnexpectedEnd)?);
                    Ok(())
                })?;
            }
        }
        out.extend_from_slice(input);
        Ok(())
    })
    .unwrap_or(Err(WireError::QuotaExceeded))
}

pub fn add_lengths(
    table: &ShapeTable<'_>,
    input: &[u8],
    out: &mut Vec<u8>,
) -> Result<(), WireError> {
    mcrs_minecraft_nbt::with_nbt_budget(NbtBudget::default(), || {
        let mut input = input;
        let count = read_var_int(&mut input, WireError::of_frame)?;
        put_var_int(out, count)?;
        if count > 0 {
            let item = read_var_int(&mut input, WireError::of_frame)?;
            put_var_int(out, item)?;
            let values = length(&mut input)?;
            put_length(out, values)?;
            let removals = length(&mut input)?;
            put_length(out, removals)?;
            for _ in 0..values {
                let component = read_type(table, &mut input)?;
                put_var_int(out, i32::from(component.0))?;
                let mut rest = input;
                table
                    .check(component, &mut rest, STACK_LEVEL + 2)
                    .map_err(WireError::of_shape)?;
                let size = input.len().saturating_sub(rest.len());
                put_length(out, size)?;
                out.extend_from_slice(input.get(..size).ok_or(WireError::UnexpectedEnd)?);
                input = rest;
            }
        }
        out.extend_from_slice(input);
        Ok(())
    })
    .unwrap_or(Err(WireError::QuotaExceeded))
}
