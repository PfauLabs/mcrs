use crate::item_stack_argument::{ItemError, ItemLookup};
use mcrs_command_reader::{Argument, Reader};
use mcrs_command_syntax::SyntaxError;
use mcrs_minecraft_command::{Source, read_identifier};
use mcrs_minecraft_item_key::registry_keys::ITEM;
use mcrs_minecraft_item_shape::{NameLookup, NameTable};
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_resource::ResourceLocation;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemPredicate {
    Any,
    Item(Kind),
    Tag(Vec<Kind>),
}

impl ItemPredicate {
    #[must_use]
    pub fn test(&self, kind: Kind) -> bool {
        match self {
            ItemPredicate::Any => true,
            ItemPredicate::Item(item) => *item == kind,
            ItemPredicate::Tag(members) => members.contains(&kind),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemPredicateArgument;

impl<L: ItemLookup> Argument<Source<'_, L>> for ItemPredicateArgument {
    type Value<'a> = ItemPredicate;
    type Error = ItemError;

    fn parse(
        &self,
        reader: &mut Reader<'_>,
        source: &Source<'_, L>,
    ) -> Result<ItemPredicate, SyntaxError<ItemError>> {
        if reader.accept('*') {
            return Ok(ItemPredicate::Any);
        }
        let tag = reader.accept('#');
        let id = read_identifier::<ItemError>(reader)?;
        let lookup = source.lookup;
        let names = lookup.item_names();
        let kind_of = |name: ResourceLocation<'_>| {
            let kind = names.as_ref()?.id(NameTable::Item, name)?;
            Some(Kind(kind))
        };
        if tag {
            if !lookup.has_tag(ITEM.location(), id.identifier) {
                return Err(SyntaxError::argument(
                    ItemError::TagUnknown(id.span),
                    reader.cursor(),
                ));
            }
            let members = lookup
                .tag_entries(ITEM.location(), id.identifier)
                .filter_map(|entry| ResourceLocation::read(entry).ok())
                .filter_map(kind_of)
                .collect();
            return Ok(ItemPredicate::Tag(members));
        }
        kind_of(id.identifier)
            .map(ItemPredicate::Item)
            .ok_or_else(|| {
                SyntaxError::argument(ItemError::ItemIdInvalid(id.span), reader.cursor())
            })
    }
}
