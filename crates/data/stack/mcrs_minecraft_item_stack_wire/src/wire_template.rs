use std::io::Write;

use alloc::vec::Vec;

use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::is_air;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape::{IdNames, NameIds};
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_nbt::NbtBudget;
use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::Encode;

use crate::WireError;
use crate::var_int::put_var_int;
use crate::var_int::read_var_int;
use crate::wire;
use crate::wire::Entries;
use crate::wire::STACK_LEVEL;
use crate::wire_frame::codec_error;
use crate::wire_scan;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WireTemplate {
    bytes: Vec<u8>,
    kind: Kind,
    count: Count,
}

impl WireTemplate {
    pub fn write<L: NameIds + IdNames>(
        template: &ItemTemplate,
        names: &L,
    ) -> Result<Self, WireError> {
        let item = names
            .name(NameTable::Item, template.kind.0)
            .ok_or(WireError::UnnamedId(NameTable::Item))?;
        if is_air(item) {
            return Err(WireError::EmptyStack);
        }
        let mut bytes = Vec::new();
        put_var_int(&mut bytes, i32::from(template.kind.0))?;
        put_var_int(&mut bytes, i32::from(template.count.get()))?;
        wire::write_patch(template.patch(), names, Entries::Bare, &mut bytes)?;
        Ok(Self {
            bytes,
            kind: template.kind,
            count: template.count,
        })
    }

    pub fn read<L: NameIds + IdNames>(&self, names: &L) -> Result<ItemTemplate, WireError> {
        let item = names
            .name(NameTable::Item, self.kind.0)
            .ok_or(WireError::UnknownItem(i32::from(self.kind.0)))?;
        if is_air(item) {
            return Err(WireError::EmptyStack);
        }
        mcrs_minecraft_nbt::with_nbt_budget(NbtBudget::default(), || self.read_patch(names))
            .unwrap_or(Err(WireError::QuotaExceeded))
    }

    fn read_patch<L: NameIds + IdNames>(&self, names: &L) -> Result<ItemTemplate, WireError> {
        let mut input = self.bytes.as_slice();
        read_var_int(&mut input, WireError::of_frame)?;
        read_var_int(&mut input, WireError::of_frame)?;
        let mut template = ItemTemplate::new(self.kind, self.count);
        wire::read_patch(&mut input, names, Entries::Bare, STACK_LEVEL, &mut template)?;
        if !input.is_empty() {
            return Err(WireError::Malformed);
        }
        Ok(template)
    }

    #[must_use]
    pub fn kind(&self) -> Kind {
        self.kind
    }

    #[must_use]
    pub fn count(&self) -> Count {
        self.count
    }

    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    fn scan(input: &mut &[u8]) -> Result<Self, WireError> {
        let start = *input;
        let (kind, count) =
            mcrs_minecraft_nbt::with_nbt_budget(NbtBudget::default(), || scan_template(input))
                .unwrap_or(Err(WireError::QuotaExceeded))?;
        let used = start.len().saturating_sub(input.len());
        let bytes = start.get(..used).ok_or(WireError::Malformed)?;
        Ok(Self {
            bytes: bytes.to_vec(),
            kind,
            count,
        })
    }
}

fn scan_template(input: &mut &[u8]) -> Result<(Kind, Count), WireError> {
    let id = read_var_int(input, WireError::of_frame)?;
    let kind = u16::try_from(id)
        .map(Kind)
        .map_err(|_| WireError::UnknownItem(id))?;
    let count = u8::try_from(read_var_int(input, WireError::of_frame)?)
        .ok()
        .and_then(Count::new)
        .ok_or(WireError::CountOutOfRange)?;
    wire_scan::scan_patch(&SHAPES, input, Entries::Bare, &mut |_, _| {}, &mut |_| {})?;
    Ok((kind, count))
}

impl Encode for WireTemplate {
    fn encode(&self, mut w: impl Write) -> mcrs_minecraft_wire::Result<()> {
        Ok(w.write_all(self.bytes())?)
    }
}

impl Decode<'_> for WireTemplate {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        Self::scan(r).map_err(codec_error)
    }
}
