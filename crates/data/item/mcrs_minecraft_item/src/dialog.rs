use mcrs_minecraft_item_component_key::registry_keys;
use mcrs_minecraft_item_shape_codec::{Dialog, DialogPart};
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt_serde::{from_tag, to_nbt_compound};
use mcrs_minecraft_registries::{
    FromWire, Named, Namer, Refs, Resolve, ResolveError, Resolved, Resolver, WireNames,
};
use mcrs_minecraft_resource::RegistryValue;

use crate::{ItemValue, Text};
type ClickEvent<M> = mcrs_minecraft_text::ClickEvent<ItemValue<M>>;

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

fn check<C: Resolver>(part: DialogPart<'_, ItemValue<Named>>, ctx: &C) -> Result<(), ResolveError> {
    match part {
        DialogPart::Text(text) => Text::resolve(text.clone(), ctx).map(drop),
        DialogPart::Item(item) => ItemValue::<Resolved>::resolve(item.clone(), ctx).map(drop),
        DialogPart::Click(event) => ClickEvent::<Resolved>::resolve(event.clone(), ctx).map(drop),
        DialogPart::Dialog(dialog) => DialogRef::resolve(dialog.clone(), ctx).map(drop),
        DialogPart::Tag(tag) => ctx.tag(tag).map(drop),
    }
}

fn not_a_dialog(error: impl ToString) -> ResolveError {
    ResolveError::new(error.to_string())
}

impl Resolve for ResolvedDialog {
    type Named = Dialog<ItemValue<Named>>;

    fn resolve<C: Resolver>(named: Self::Named, ctx: &C) -> Result<Self, ResolveError> {
        named.try_for_each_part(&mut |part| check(part, ctx))?;
        to_nbt_compound(&named).map(Self).map_err(not_a_dialog)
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
