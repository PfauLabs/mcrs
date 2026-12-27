use mcrs_minecraft_item_component_key::registry_keys;
use mcrs_minecraft_item_shape_codec::{ComponentPatchFile, Dialog, DialogPart, check_dialog};
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt_serde::{from_tag, to_nbt_compound};
use mcrs_minecraft_registries::{
    FromWire, Namer, Refs, Resolve, ResolveError, Resolved, Resolver, WireNames,
};
use mcrs_minecraft_resource::{RegistryValue, ResourceLocationBuf};
use mcrs_minecraft_text::{ItemHover, TextMap};

use crate::resolved_item::ResolverNames;
use crate::{ItemValue, canonical_component};

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedDialog(pub NbtCompound);

impl RegistryValue for ResolvedDialog {
    type Registry = registry_keys::Dialog;
}

pub type DialogRef<M = Resolved> =
    mcrs_minecraft_registries::Ref<M, registry_keys::Dialog, <M as Refs>::Value<ResolvedDialog>>;

impl<M: Refs> mcrs_minecraft_text::TextTypes for ItemValue<M> {
    type EntityKey = M::Id<mcrs_minecraft_entity_type_key::entity_type_keys::EntityType>;
    type Dialog = DialogRef<M>;
}

fn not_a_dialog(error: impl ToString) -> ResolveError {
    ResolveError::new(error.to_string())
}

struct Canonical;

impl TextMap<ItemHover, ItemHover> for Canonical {
    fn item(&self, item: &ItemHover) -> Result<ItemHover, ResolveError> {
        let mut item = item.clone();
        for (key, value) in &mut item.components.child_tags {
            if let Some((full, written)) = canonical_component(key, value) {
                *key = full;
                *value = written;
            }
        }
        Ok(item)
    }

    fn entity(&self, entity: &ResourceLocationBuf) -> Result<ResourceLocationBuf, ResolveError> {
        Ok(entity.clone())
    }

    fn dialog(
        &self,
        dialog: &mcrs_minecraft_text::DialogRef,
    ) -> Result<mcrs_minecraft_text::DialogRef, ResolveError> {
        use mcrs_minecraft_text::DialogRef::Inline;
        let Inline(held) = dialog else {
            return Ok(dialog.clone());
        };
        let Ok(mut nested) = from_tag::<Dialog>(NbtTag::Compound(held.clone())) else {
            return Ok(dialog.clone());
        };
        canonicalize(&mut nested)?;
        to_nbt_compound(&nested).map(Inline).map_err(not_a_dialog)
    }
}

fn canonicalize<C>(dialog: &mut Dialog<C>) -> Result<(), ResolveError> {
    dialog.try_for_each_part(&mut |part| {
        match part {
            DialogPart::Text(text) => *text = text.map(&Canonical)?,
            DialogPart::Item(item) => *item = Canonical.item(item)?,
            DialogPart::Click(event) => *event = event.map(&Canonical)?,
            DialogPart::Dialog(nested) => *nested = Canonical.dialog(nested)?,
            DialogPart::Tag(_) => {}
        }
        Ok(())
    })
}

impl Resolve for ResolvedDialog {
    type Named = Dialog<ComponentPatchFile>;

    fn resolve<C: Resolver>(mut named: Self::Named, ctx: &C) -> Result<Self, ResolveError> {
        canonicalize(&mut named)?;
        let written = to_nbt_compound(&named).map_err(not_a_dialog)?;
        check_dialog(&written, &ResolverNames::new(ctx)).map_err(not_a_dialog)?;
        Ok(Self(written))
    }

    fn name<C: Namer>(&self, _: &C) -> Result<Self::Named, ResolveError> {
        from_tag(NbtTag::Compound(self.0.clone())).map_err(not_a_dialog)
    }
}

impl FromWire for ResolvedDialog {
    type Wire = Self;

    fn from_wire<C: WireNames>(wire: Self, _: &C) -> Result<Self, ResolveError> {
        Ok(wire)
    }

    fn to_wire<C: WireNames>(&self, _: &C) -> Result<Self, ResolveError> {
        Ok(self.clone())
    }
}
