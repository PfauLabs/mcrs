use mcrs_minecraft_nbt::NbtBudget;

use crate::WireError;
use crate::entries::Entries;
use crate::nbt_level::STACK_LEVEL;
use crate::skip_value::scan_patch;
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
        scan_patch(input, entries, STACK_LEVEL)?;
    }
    Ok(head)
}

pub(crate) fn read_head(input: &mut &[u8]) -> Result<Head, WireError> {
    let count = read_var_int(input, WireError::of_frame)?;
    if count <= 0 {
        return Ok(Head { count, item: 0 });
    }
    let item = read_var_int(input, WireError::of_frame)?;
    Ok(Head { count, item })
}
