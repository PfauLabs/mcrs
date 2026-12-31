use alloc::vec::Vec;

use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::is_air;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape::{IdNames, NameIds};
use mcrs_minecraft_item_stack::Count;
use mcrs_minecraft_item_stack::ItemTemplate;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::{Encode, Sink};

use crate::WireError;
use crate::var_int::put_var_int;
use crate::var_int::read_var_int;
use crate::wire;
use crate::wire::Entries;
use crate::wire::STACK_LEVEL;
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

    pub fn read<L: NameIds + IdNames>(
        &self,
        names: &L,
        budget: &mut Budget,
    ) -> Result<ItemTemplate, WireError> {
        wire::check_kind(self.kind, names)?;
        let mut input = self.bytes.as_slice();
        read_var_int(&mut input, WireError::of_frame)?;
        read_var_int(&mut input, WireError::of_frame)?;
        let mut template = ItemTemplate::new(self.kind, self.count);
        wire::read_patch(
            &mut input,
            names,
            Entries::Bare,
            STACK_LEVEL,
            &mut template,
            budget,
        )?;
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

    pub fn scan(input: &mut &[u8], budget: &mut Budget) -> Result<Self, WireError> {
        let start = *input;
        let (kind, count) = scan_template(input, budget)?;
        let used = start.len().saturating_sub(input.len());
        let bytes = start.get(..used).ok_or(WireError::Malformed)?;
        Ok(Self {
            bytes: bytes.to_vec(),
            kind,
            count,
        })
    }
}

fn scan_template(input: &mut &[u8], budget: &mut Budget) -> Result<(Kind, Count), WireError> {
    let id = read_var_int(input, WireError::of_frame)?;
    let kind = u16::try_from(id)
        .map(Kind)
        .map_err(|_| WireError::UnknownItem(id))?;
    let count = u8::try_from(read_var_int(input, WireError::of_frame)?)
        .ok()
        .and_then(Count::new)
        .ok_or(WireError::CountOutOfRange)?;
    wire_scan::scan_patch(
        &SHAPES,
        input,
        Entries::Bare,
        &mut |_, _| {},
        &mut |_| {},
        budget,
    )?;
    Ok((kind, count))
}

impl Encode for WireTemplate {
    fn encode(&self, out: &mut impl Sink) -> mcrs_minecraft_wire::Result<()> {
        out.put(self.bytes());
        Ok(())
    }
}

impl Decode<'_> for WireTemplate {
    fn decode(r: &mut &[u8]) -> mcrs_minecraft_wire::Result<Self> {
        Self::scan(r, &mut Budget::unlimited()).map_err(mcrs_minecraft_wire::Error::from)
    }
}
