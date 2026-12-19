use core::fmt;
use mcrs_command_reader::{Argument, Reader};
use mcrs_command_syntax::{LibraryError, Span, SyntaxError};
use mcrs_minecraft_command::{
    ErrorText, Lookup, NoLookup, ResourceError, Source, identifier_text, read_identifier, snbt_text,
};
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_shape::{NameLookup, NameTable, is_air};
use mcrs_minecraft_item_stack::{Count, ItemStack, ItemTemplate, Kind, PatchEntry, SavedError};
use mcrs_minecraft_item_stack_saved::read_saved_patch;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_snbt::{SnbtError, read_tag};
use mcrs_minecraft_text::{IntoText, Text};

pub trait ItemLookup: Lookup {
    fn item_names(&self) -> Option<RegistryNames<'_>>;
}

impl ItemLookup for NoLookup {
    fn item_names(&self) -> Option<RegistryNames<'_>> {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum ItemError {
    ItemIdInvalid(Span),
    TagUnknown(Span),
    ComponentExpected,
    ComponentUnknown(Span),
    ComponentRepeated(Span),
    ComponentMalformed { component: Span, cause: SavedError },
    Nbt(SnbtError),
    Resource(ResourceError),
}

impl fmt::Display for ItemError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ItemError::ItemIdInvalid(_) => "unknown item",
            ItemError::TagUnknown(_) => "unknown item tag",
            ItemError::ComponentExpected => "expected a component",
            ItemError::ComponentUnknown(_) => "unknown component type",
            ItemError::ComponentRepeated(_) => "repeated component type",
            ItemError::ComponentMalformed { .. } => "malformed component",
            ItemError::Nbt(_) => "invalid SNBT",
            ItemError::Resource(error) => return fmt::Display::fmt(error, f),
        })
    }
}

impl core::error::Error for ItemError {}

impl From<ResourceError> for ItemError {
    fn from(error: ResourceError) -> Self {
        ItemError::Resource(error)
    }
}

impl ErrorText for ItemError {
    fn text(&self, input: &str) -> Text {
        match *self {
            ItemError::ItemIdInvalid(id) => {
                Text::translate("argument.item.id.invalid", vec![identifier_text(input, id)])
            }
            ItemError::TagUnknown(id) => Text::translate(
                "arguments.item.tag.unknown",
                vec![identifier_text(input, id)],
            ),
            ItemError::ComponentExpected => {
                Text::translate("arguments.item.component.expected", vec![])
            }
            ItemError::ComponentUnknown(id) => Text::translate(
                "arguments.item.component.unknown",
                vec![identifier_text(input, id)],
            ),
            ItemError::ComponentRepeated(id) => Text::translate(
                "arguments.item.component.repeated",
                vec![identifier_text(input, id)],
            ),
            ItemError::ComponentMalformed { component, cause } => Text::translate(
                "arguments.item.component.malformed",
                vec![
                    identifier_text(input, component),
                    cause.to_string().into_text(),
                ],
            ),
            ItemError::Nbt(error) => snbt_text(input, error),
            ItemError::Resource(error) => error.text(input),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ItemInput {
    kind: Kind,
    stack: Option<ItemStack>,
}

impl ItemInput {
    #[must_use]
    pub fn kind(&self) -> Kind {
        self.kind
    }

    #[must_use]
    pub fn stack(&self) -> Option<&ItemStack> {
        self.stack.as_ref()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemStackArgument;

impl<L: ItemLookup> Argument<Source<'_, L>> for ItemStackArgument {
    type Value<'a> = ItemInput;
    type Error = ItemError;

    fn parse(
        &self,
        reader: &mut Reader<'_>,
        source: &Source<'_, L>,
    ) -> Result<ItemInput, SyntaxError<ItemError>> {
        let start = reader.cursor();
        let item = read_identifier::<ItemError>(reader)?;
        let names = source.lookup.item_names();
        let found = names.as_ref().and_then(|names| {
            let kind = names.id(NameTable::Item, item.identifier)?;
            Some((names, Kind(kind)))
        });
        let Some((names, kind)) = found else {
            reader.set_cursor(start);
            return Err(SyntaxError::argument(
                ItemError::ItemIdInvalid(item.span),
                start,
            ));
        };
        let mut template = ItemTemplate::new(kind, Count::ONE);
        if reader.accept('[') {
            read_patch(reader, names, &mut template)?;
        }
        let stack = (!is_air(item.identifier)).then(|| ItemStack::normalize(template, names));
        Ok(ItemInput { kind, stack })
    }
}

fn read_patch<'a>(
    reader: &mut Reader<'a>,
    names: &RegistryNames<'_>,
    template: &mut ItemTemplate,
) -> Result<(), SyntaxError<ItemError>> {
    if reader.accept(']') {
        return Ok(());
    }
    if reader.peek().is_none() {
        return Err(SyntaxError::library(
            LibraryError::ExpectedSymbol(']'),
            reader.cursor(),
        ));
    }
    let mut seen: Vec<ResourceLocation<'a>> = Vec::new();
    loop {
        reader.skip_whitespace();
        let removal = reader.accept('!');
        if reader.peek().is_none() {
            return Err(component_expected(reader));
        }
        let type_start = reader.cursor();
        let name = read_identifier::<ItemError>(reader)?;
        let component = DataComponentType::get(name.identifier);
        let known = match component {
            Some(component) => component.is_persistent(),
            None => {
                !removal
                    && names
                        .id(NameTable::DataComponentType, name.identifier)
                        .is_some()
            }
        };
        if !known {
            reader.set_cursor(type_start);
            return Err(SyntaxError::argument(
                ItemError::ComponentUnknown(name.span),
                type_start,
            ));
        }
        if seen.contains(&name.identifier) {
            return Err(SyntaxError::unplaced(ItemError::ComponentRepeated(
                name.span,
            )));
        }
        seen.push(name.identifier);
        match component.filter(|_| removal) {
            Some(component) => {
                template.put_entry(PatchEntry::Removal(ComponentType(component.id().number())));
            }
            None => read_value(reader, names, name.span, template)?,
        }
        reader.skip_whitespace();
        if reader.accept(',') {
            reader.skip_whitespace();
            if reader.peek().is_none() {
                return Err(component_expected(reader));
            }
            if reader.accept(']') {
                return Ok(());
            }
            continue;
        }
        if reader.accept(']') {
            return Ok(());
        }
        return Err(SyntaxError::library(
            LibraryError::ExpectedSymbol(']'),
            reader.cursor(),
        ));
    }
}

fn read_value(
    reader: &mut Reader<'_>,
    names: &RegistryNames<'_>,
    component: Span,
    template: &mut ItemTemplate,
) -> Result<(), SyntaxError<ItemError>> {
    reader.skip_whitespace();
    reader.expect('=')?;
    reader.skip_whitespace();
    let value_start = reader.cursor();
    let (tag, end) = read_tag(reader.input(), value_start)
        .map_err(|error| SyntaxError::argument(ItemError::Nbt(error), error.position))?;
    reader.set_cursor(end);
    let mut saved = NbtCompound::new();
    saved.put(component.text(reader.input()), tag);
    let patch = read_saved_patch(&saved, names).map_err(|cause| {
        SyntaxError::argument(
            ItemError::ComponentMalformed { component, cause },
            value_start,
        )
    })?;
    for entry in &patch {
        template.put_entry(entry.clone());
    }
    Ok(())
}

fn component_expected(reader: &Reader<'_>) -> SyntaxError<ItemError> {
    SyntaxError::argument(ItemError::ComponentExpected, reader.cursor())
}
