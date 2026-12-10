use mcrs_minecraft_item_component::PatchEntry;
use mcrs_minecraft_item_component::Profile;
use mcrs_minecraft_nbt::MAX_DEPTH;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt::nbt_tag::deepest;
use mcrs_minecraft_nbt_serde::depth_of;
use mcrs_minecraft_resource::ResourceLocation;

use crate::fault::Fault;
use crate::nbt_level::STACK_LEVEL;
use crate::saved_form::saved_patch;
use crate::saved_sink::Field;
use crate::saved_sink::KeyedEntry;
use crate::saved_sink::Leaf;
use crate::saved_sink::SavedSink;
use crate::saved_sink::WireOnly;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_shape::Saved;
use mcrs_minecraft_item_shape::shapes::SHAPES;

const SHALLOW_BYTES: usize = 2 * (MAX_DEPTH as usize - 32);

pub(crate) fn nbt_depth<L: NameLookup>(patch: &[PatchEntry], names: &L) -> Result<u32, Fault> {
    let components = saved_patch(patch, names, &mut DepthSink, STACK_LEVEL, Fault::TooDeep)?;
    Ok(DepthSink.fields([Field::optional("components", components)]))
}

pub(crate) fn check_saved_depth<L: NameLookup>(
    patch: &[PatchEntry],
    names: &L,
) -> Result<(), Fault> {
    let held = nbt_depth(patch, names)?;
    let deepest = patch
        .iter()
        .filter_map(|entry| match entry {
            PatchEntry::UndecodedWire(value) if value.bytes().len() >= SHALLOW_BYTES => {
                Saved::new(SHAPES, value.component(), value.bytes(), names)
            }
            _ => None,
        })
        .map(|saved| depth_of(&saved, MAX_DEPTH).unwrap_or(0).saturating_add(2))
        .fold(held, u32::max);
    if deepest > MAX_DEPTH {
        return Err(Fault::TooDeep);
    }
    Ok(())
}

pub(crate) fn check_nbt_depth<L: NameLookup>(patch: &[PatchEntry], names: &L) -> Result<(), Fault> {
    if nbt_depth(patch, names)? > MAX_DEPTH {
        return Err(Fault::TooDeep);
    }
    Ok(())
}

fn deepest_of(levels: impl IntoIterator<Item = Result<u32, Fault>>) -> Result<u32, Fault> {
    let mut deepest = 0;
    for level in levels {
        deepest = level?.max(deepest);
    }
    Ok(deepest.saturating_add(1))
}

struct DepthSink;

impl SavedSink for DepthSink {
    type Node = u32;

    const WIRE_ONLY: WireOnly = WireOnly::Skip;

    fn leaf(&self, _: Leaf<'_>) -> u32 {
        0
    }

    fn profile(&mut self, profile: &Profile) -> Option<u32> {
        depth_of(profile, MAX_DEPTH)
    }

    fn compound(&mut self, compound: &NbtCompound) -> Option<u32> {
        Some(compound.depth(MAX_DEPTH))
    }

    fn tag(&mut self, tag: &NbtTag) -> Option<u32> {
        Some(tag.depth(MAX_DEPTH))
    }

    fn entity_data(&mut self, data: &NbtCompound, _: ResourceLocation<'_>) -> Option<u32> {
        self.compound(data)
    }

    fn fields(&self, fields: impl IntoIterator<Item = Field<u32>>) -> u32 {
        deepest(fields.into_iter().filter_map(|field| field.value))
    }

    fn list<T>(
        &mut self,
        items: impl IntoIterator<Item = T>,
        mut element: impl FnMut(&mut Self, T) -> Result<u32, Fault>,
    ) -> Result<u32, Fault> {
        deepest_of(items.into_iter().map(|item| element(self, item)))
    }

    fn keyed_map<'a, T>(
        &mut self,
        items: impl IntoIterator<Item = T>,
        mut entry: impl FnMut(&mut Self, T) -> Result<KeyedEntry<'a, u32>, Fault>,
    ) -> Result<u32, Fault> {
        deepest_of(
            items
                .into_iter()
                .map(|item| entry(self, item).map(|entry| entry.value)),
        )
    }
}
