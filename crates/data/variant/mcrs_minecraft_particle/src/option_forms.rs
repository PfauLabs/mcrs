use mcrs_minecraft_wire::{Decode, VarInt};

const VIBRATION_BLOCK_LEN: usize = 8;
const VIBRATION_ENTITY_LEN: usize = 4;
const TRAIL_TARGET_AND_COLOR_LEN: usize = 28;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionsForm {
    BlockState,
    Stack,
    Fixed(usize),
    VarInt,
    Vibration,
    Trail,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OptionsRow {
    pub id: u32,
    pub form: OptionsForm,
}

#[derive(Clone, Copy, Debug)]
pub struct OptionsTable {
    rows: &'static [OptionsRow],
}

impl OptionsTable {
    #[must_use]
    pub(crate) const fn new(rows: &'static [OptionsRow]) -> Self {
        Self { rows }
    }

    #[must_use]
    pub fn form(&self, id: u32) -> Option<OptionsForm> {
        self.rows
            .iter()
            .find(|row| row.id == id)
            .map(|row| row.form)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipError {
    Truncated,
    Malformed,
    Stack,
}

pub fn skip_options(form: OptionsForm, input: &mut &[u8]) -> Result<(), SkipError> {
    match form {
        OptionsForm::BlockState | OptionsForm::VarInt => skip_var_int(input),
        OptionsForm::Stack => Err(SkipError::Stack),
        OptionsForm::Fixed(len) => skip(input, len),
        OptionsForm::Vibration => {
            match read_var_int(input)? {
                0 => skip(input, VIBRATION_BLOCK_LEN)?,
                1 => {
                    skip_var_int(input)?;
                    skip(input, VIBRATION_ENTITY_LEN)?;
                }
                _ => return Err(SkipError::Malformed),
            }
            skip_var_int(input)
        }
        OptionsForm::Trail => {
            skip(input, TRAIL_TARGET_AND_COLOR_LEN)?;
            skip_var_int(input)
        }
    }
}

fn skip(input: &mut &[u8], len: usize) -> Result<(), SkipError> {
    let (_, rest) = input.split_at_checked(len).ok_or(SkipError::Truncated)?;
    *input = rest;
    Ok(())
}

fn read_var_int(input: &mut &[u8]) -> Result<i32, SkipError> {
    VarInt::decode(input)
        .map(|value| value.0)
        .map_err(|_| SkipError::Truncated)
}

fn skip_var_int(input: &mut &[u8]) -> Result<(), SkipError> {
    read_var_int(input).map(drop)
}

include!("../generated/option_forms.rs");
