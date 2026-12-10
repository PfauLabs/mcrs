use core::ops::RangeInclusive;

use mcrs_minecraft_item_component::Bees;
use mcrs_minecraft_item_component::Builtin;
use mcrs_minecraft_item_component::BuiltinKey;
use mcrs_minecraft_item_component::BundleContents;
use mcrs_minecraft_item_component::ChargedProjectiles;
use mcrs_minecraft_item_component::EnchantmentGlintOverride;
use mcrs_minecraft_item_component::EntityData;
use mcrs_minecraft_item_component::ItemTemplate;
use mcrs_minecraft_item_component::MapId;
use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component::RepairCost;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_resource::ResourceLocation;

use crate::fault::Fault;
use crate::is_air::is_air;
use crate::nbt_bytes::decode;
use crate::nbt_level::LIST_TEMPLATE_LEVELS;
use crate::nbt_level::STACK_LEVEL;
use crate::saved_sink::Field;
use crate::saved_sink::KeyedEntry;
use crate::saved_sink::Leaf;
use crate::saved_sink::MapKey;
use crate::saved_sink::SavedSink;
use crate::saved_sink::WireOnly;
use crate::value_range::NOT_NEGATIVE;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::NameTable;
use mcrs_minecraft_item_shape::Saved;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_nbt::MAX_DEPTH;

pub(crate) fn saved_form<S: SavedSink, L: NameLookup>(
    value: &Builtin,
    names: &L,
    sink: &mut S,
) -> Result<S::Node, Fault> {
    saved_form_at(value, names, sink, STACK_LEVEL)
}

fn saved_form_at<S: SavedSink, L: NameLookup>(
    value: &Builtin,
    names: &L,
    sink: &mut S,
    depth: u32,
) -> Result<S::Node, Fault> {
    let walk = Walk {
        component: value.key(),
        names,
        depth,
    };
    match value {
        Builtin::ChargedProjectiles(ChargedProjectiles(projectiles)) => {
            if projectiles.len() > ChargedProjectiles::MAX_PROJECTILES {
                return Err(Fault::OutOfRange(walk.component));
            }
            sink.list(projectiles.iter(), |sink, stack| {
                walk.template(sink, stack, LIST_TEMPLATE_LEVELS)
            })
        }
        Builtin::BundleContents(BundleContents(stacks)) => sink
            .list(stacks.iter(), |sink, stack| {
                walk.template(sink, stack, LIST_TEMPLATE_LEVELS)
            }),
        _ => flat_saved_form(&walk, value, sink),
    }
}

#[inline(never)]
fn flat_saved_form<S: SavedSink, L: NameLookup>(
    walk: &Walk<'_, L>,
    value: &Builtin,
    sink: &mut S,
) -> Result<S::Node, Fault> {
    match value {
        Builtin::RepairCost(RepairCost(cost)) => walk.int(sink, *cost, NOT_NEGATIVE),
        Builtin::MapId(MapId(id)) => Ok(sink.leaf(Leaf::Int(*id))),
        Builtin::Profile(profile) => sink.profile(profile).ok_or(Fault::BadValue(walk.component)),
        Builtin::EnchantmentGlintOverride(EnchantmentGlintOverride(value)) => {
            Ok(sink.leaf(Leaf::Boolean(*value)))
        }
        Builtin::ChargedProjectiles(_) | Builtin::BundleContents(_) => {
            saved_form_at(value, walk.names, sink, walk.depth)
        }
        Builtin::Bees(Bees(occupants)) => sink.list(occupants.iter(), |sink, occupant| {
            let entity_data = walk.entity_data(sink, &occupant.entity_data)?;
            Ok(sink.fields([
                Field::new("entity_data", entity_data),
                Field::new(
                    "ticks_in_hive",
                    sink.leaf(Leaf::Int(occupant.ticks_in_hive)),
                ),
                Field::new(
                    "min_ticks_in_hive",
                    sink.leaf(Leaf::Int(occupant.min_ticks_in_hive)),
                ),
            ]))
        }),
    }
}

struct Walk<'names, L> {
    component: BuiltinKey,
    names: &'names L,
    depth: u32,
}

impl<L: NameLookup> Walk<'_, L> {
    fn int<S: SavedSink>(
        &self,
        sink: &S,
        value: i32,
        range: RangeInclusive<i32>,
    ) -> Result<S::Node, Fault> {
        if range.contains(&value) {
            Ok(sink.leaf(Leaf::Int(value)))
        } else {
            Err(Fault::OutOfRange(self.component))
        }
    }

    fn name(&self, table: NameTable, id: u16) -> Result<ResourceLocation<'_>, Fault> {
        self.names.name(table, id).ok_or(Fault::UnnamedId {
            component: self.component,
            table,
        })
    }

    fn template<S: SavedSink>(
        &self,
        sink: &mut S,
        stack: &ItemTemplate,
        levels: u32,
    ) -> Result<S::Node, Fault> {
        let depth = self.depth.saturating_add(levels);
        if depth > MAX_DEPTH {
            return Err(Fault::TooDeep);
        }
        let item = self.name(NameTable::Item, stack.kind.0)?;
        if is_air(item) {
            return Err(Fault::BadValue(self.component));
        }
        let count = stack.count.get();
        saved_patch(
            stack.patch(),
            self.names,
            sink,
            depth,
            Fault::BadValue(self.component),
        )
        .map(|components| template_fields(sink, item, count, components))
    }

    fn entity_data<S: SavedSink>(&self, sink: &mut S, data: &EntityData) -> Result<S::Node, Fault> {
        let entity_type = self.name(NameTable::EntityType, data.entity_type.0)?;
        sink.entity_data(data.data(), entity_type)
            .ok_or(Fault::BadValue(self.component))
    }
}

pub(crate) fn saved_patch<S: SavedSink, L: NameLookup>(
    patch: &[PatchEntry],
    names: &L,
    sink: &mut S,
    depth: u32,
    unsaved: Fault,
) -> Result<Option<S::Node>, Fault> {
    let mut entries = patch
        .iter()
        .filter(|entry| is_saved(entry, S::WIRE_ONLY))
        .peekable();
    if entries.peek().is_none() {
        return Ok(None);
    }
    sink.keyed_map(entries, |sink, entry| {
        patch_entry(names, sink, entry, depth, unsaved)
    })
    .map(Some)
}

fn patch_entry<'entry, S: SavedSink, L: NameLookup>(
    names: &L,
    sink: &mut S,
    entry: &'entry PatchEntry,
    depth: u32,
    unsaved: Fault,
) -> Result<KeyedEntry<'entry, S::Node>, Fault> {
    match entry {
        PatchEntry::Value(value) => {
            let key = MapKey::Name(value.key().location().ok_or(unsaved)?);
            saved_form_at(value, names, sink, depth).map(|value| KeyedEntry { key, value })
        }
        _ => flat_patch_entry(names, sink, entry, depth, unsaved),
    }
}

#[inline(never)]
fn flat_patch_entry<'entry, S: SavedSink, L: NameLookup>(
    names: &L,
    sink: &mut S,
    entry: &'entry PatchEntry,
    depth: u32,
    unsaved: Fault,
) -> Result<KeyedEntry<'entry, S::Node>, Fault> {
    Ok(match entry {
        PatchEntry::Value(_) => return patch_entry(names, sink, entry, depth, unsaved),
        PatchEntry::Removal(component) => KeyedEntry {
            key: MapKey::Removal(component.location().ok_or(unsaved)?),
            value: sink.fields([]),
        },
        PatchEntry::Undecoded(value) => {
            let tag = decode(&value.bytes).map_err(|_| Fault::TooDeep)?;
            KeyedEntry {
                key: MapKey::Name(value.name.as_location()),
                value: sink.tag(&tag).ok_or(unsaved)?,
            }
        }
        PatchEntry::UndecodedRemoval(component) => KeyedEntry {
            key: MapKey::Removal(
                DataComponentType::ALL
                    .get(usize::from(component.0))
                    .ok_or(unsaved)?
                    .location(),
            ),
            value: sink.fields([]),
        },
        PatchEntry::UndecodedWire(value) => {
            let component = value.component();
            let refused = match unsaved {
                Fault::BadValue(builtin) => Fault::WireValueOnly {
                    component: builtin,
                    component_type: component,
                },
                other => other,
            };
            let kind = DataComponentType::ALL
                .get(usize::from(component.0))
                .ok_or(refused)?;
            let saved = Saved::new(SHAPES, component, value.bytes(), names).ok_or(refused)?;
            KeyedEntry {
                key: MapKey::Name(kind.location()),
                value: sink.shaped(&saved).ok_or(refused)?,
            }
        }
        PatchEntry::Custom(_) => return Err(unsaved),
    })
}

#[inline(never)]
fn template_fields<S: SavedSink>(
    sink: &S,
    item: ResourceLocation<'_>,
    count: u8,
    components: Option<S::Node>,
) -> S::Node {
    let count = (count != 1).then(|| sink.leaf(Leaf::Int(i32::from(count))));
    sink.fields([
        Field::new("id", sink.leaf(Leaf::Name(item))),
        Field::optional("count", count),
        Field::optional("components", components),
    ])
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
