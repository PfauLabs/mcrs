use alloc::vec::Vec;

use mcrs_minecraft_item_shape::ShapeTable;
use mcrs_minecraft_nbt::NbtBudget;

use crate::WireError;
use crate::var_int::length;
use crate::var_int::put_length;
use crate::var_int::put_var_int;
use crate::var_int::read_var_int;
use crate::wire::STACK_LEVEL;
use crate::wire_scan::read_type;

pub fn strip_lengths(input: &[u8], out: &mut Vec<u8>) -> Result<(), WireError> {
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
            let kind = read_var_int(&mut input, WireError::of_frame)?;
            put_var_int(out, kind)?;
            let size = length(&mut input)?;
            let (value, rest) = input
                .split_at_checked(size)
                .ok_or(WireError::UnexpectedEnd)?;
            out.extend_from_slice(value);
            input = rest;
        }
    }
    out.extend_from_slice(input);
    Ok(())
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
