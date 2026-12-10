use mcrs_minecraft_item_component::Builtin;
use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component::RepairCost;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;

use crate::fault::Fault;
use crate::nbt_bytes::decode;
use crate::saved_sink::KeyedEntry;
use crate::saved_sink::Leaf;
use crate::saved_sink::MapKey;
use crate::saved_sink::SavedSink;
use crate::saved_sink::WireOnly;
use crate::value_range::NOT_NEGATIVE;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::Saved;
use mcrs_minecraft_item_shape::shapes::SHAPES;

pub(crate) fn saved_form<S: SavedSink>(value: &Builtin, sink: &S) -> Result<S::Node, Fault> {
    match value {
        Builtin::RepairCost(RepairCost(cost)) if NOT_NEGATIVE.contains(cost) => {
            Ok(sink.leaf(Leaf::Int(*cost)))
        }
        Builtin::RepairCost(_) => Err(Fault::OutOfRange(value.key())),
    }
}

pub(crate) fn saved_patch<S: SavedSink, L: NameLookup>(
    patch: &[PatchEntry],
    names: &L,
    sink: &mut S,
) -> Result<Option<S::Node>, Fault> {
    let mut entries = patch
        .iter()
        .filter(|entry| is_saved(entry, S::WIRE_ONLY))
        .peekable();
    if entries.peek().is_none() {
        return Ok(None);
    }
    sink.keyed_map(entries, |sink, entry| patch_entry(names, sink, entry))
        .map(Some)
}

fn patch_entry<'entry, S: SavedSink, L: NameLookup>(
    names: &L,
    sink: &mut S,
    entry: &'entry PatchEntry,
) -> Result<KeyedEntry<'entry, S::Node>, Fault> {
    match entry {
        PatchEntry::Value(value) => {
            let key = MapKey::Name(value.key().location().ok_or(Fault::TooDeep)?);
            saved_form(value, sink).map(|value| KeyedEntry { key, value })
        }
        _ => flat_patch_entry(names, sink, entry),
    }
}

#[inline(never)]
fn flat_patch_entry<'entry, S: SavedSink, L: NameLookup>(
    names: &L,
    sink: &mut S,
    entry: &'entry PatchEntry,
) -> Result<KeyedEntry<'entry, S::Node>, Fault> {
    Ok(match entry {
        PatchEntry::Value(_) => return patch_entry(names, sink, entry),
        PatchEntry::Removal(component) => KeyedEntry {
            key: MapKey::Removal(component.location().ok_or(Fault::TooDeep)?),
            value: sink.fields([]),
        },
        PatchEntry::Undecoded(value) => {
            let tag = decode(&value.bytes).map_err(|_| Fault::TooDeep)?;
            KeyedEntry {
                key: MapKey::Name(value.name.as_location()),
                value: sink.tag(&tag).ok_or(Fault::TooDeep)?,
            }
        }
        PatchEntry::UndecodedRemoval(component) => KeyedEntry {
            key: MapKey::Removal(
                DataComponentType::ALL
                    .get(usize::from(component.0))
                    .ok_or(Fault::TooDeep)?
                    .location(),
            ),
            value: sink.fields([]),
        },
        PatchEntry::UndecodedWire(value) => {
            let component = value.component();
            let refused = Fault::TooDeep;
            let kind = DataComponentType::ALL
                .get(usize::from(component.0))
                .ok_or(refused)?;
            let saved = Saved::new(SHAPES, component, value.bytes(), names).ok_or(refused)?;
            KeyedEntry {
                key: MapKey::Name(kind.location()),
                value: sink.shaped(&saved).ok_or(refused)?,
            }
        }
        PatchEntry::Custom(_) => return Err(Fault::TooDeep),
    })
}

fn is_saved(entry: &PatchEntry, wire_only: WireOnly) -> bool {
    match entry {
        PatchEntry::Custom(_) => false,
        PatchEntry::UndecodedWire(value) => {
            wire_only == WireOnly::Refuse
                && DataComponentType::ALL
                    .get(usize::from(value.component().0))
                    .is_none_or(|kind| kind.is_persistent())
        }
        PatchEntry::Value(_)
        | PatchEntry::Removal(_)
        | PatchEntry::Undecoded(_)
        | PatchEntry::UndecodedRemoval(_) => true,
    }
}
