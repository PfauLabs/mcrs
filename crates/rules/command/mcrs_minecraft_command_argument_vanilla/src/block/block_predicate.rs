use super::block_lookup::BlockLookup;
use super::error::{BlockError, BlockSubject};
use crate::pair_list::{NoValueAt, PairList, Pairs, Reached, UnclosedAt, entries};
use mcrs_command_reader::{Argument, Reader, StringArgument, StringValue};
use mcrs_command_syntax::{StringSpan, SyntaxError};
use mcrs_minecraft_block::definition::BlockEntry;
use mcrs_minecraft_block::definition::schema::{BlockProperty, PropertyValue};
use mcrs_minecraft_block_key::registry_keys::BLOCK;
use mcrs_minecraft_command::{Source, SpannedIdentifier, read_identifier};
use mcrs_minecraft_command_argument::ResourceOrTag;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_snbt::{check_compound, read_compound};
use mcrs_voxel::BlockStateId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockPredicate<'a> {
    pub subject: ResourceOrTag<'a>,
    input: &'a str,
    list: Option<usize>,
    data: Option<usize>,
}

impl<'a> BlockPredicate<'a> {
    pub(crate) fn properties(
        &self,
    ) -> impl Iterator<Item = (StringValue<'a>, StringValue<'a>)> + 'a {
        let input = self.input;
        entries(input, self.list).map(move |(name, value)| {
            (
                StringValue::new(input, name),
                StringValue::new(input, value),
            )
        })
    }

    #[must_use]
    pub fn test_data(&self, saved: impl FnOnce() -> Option<NbtCompound>) -> bool {
        let Some(start) = self.data else {
            return true;
        };
        let Ok((expected, _)) = read_compound(self.input, start) else {
            return false;
        };
        saved().is_some_and(|actual| expected.matches(&actual))
    }

    #[must_use]
    pub fn test(&self, block: &BlockEntry, state: BlockStateId) -> bool {
        self.properties().all(|(name, text)| {
            block
                .properties
                .0
                .iter()
                .find(|property| name == *property.name)
                .and_then(|property| block.value_of(state, &property.name))
                .is_some_and(|value| value_text_is(value, text))
        })
    }
}

fn integer(text: StringValue<'_>) -> Option<i32> {
    text.as_unescaped()?.parse().ok()
}

fn value_text_is(value: &PropertyValue, text: StringValue<'_>) -> bool {
    match value {
        PropertyValue::Str(name) => text == **name,
        PropertyValue::Bool(true) => text == "true",
        PropertyValue::Bool(false) => text == "false",
        PropertyValue::Int(number) => integer(text) == Some(*number),
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) enum Stage<'a> {
    #[default]
    Start,
    AfterSubject(ResourceOrTag<'a>),
    BlockName {
        block: ResourceLocation<'a>,
        list: usize,
        first: bool,
    },
    BlockEquals,
    BlockValue {
        block: ResourceLocation<'a>,
        property: usize,
    },
    BlockAfterValue {
        block: ResourceLocation<'a>,
        list: usize,
    },
    TagName {
        tag: ResourceLocation<'a>,
        list: usize,
        first: bool,
    },
    TagValue {
        tag: ResourceLocation<'a>,
        list: usize,
        name: StringSpan,
    },
    AfterList(ResourceOrTag<'a>),
    Data,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BlockPredicateArgument;

struct BlockPairs<'s, 'a> {
    stage: &'s mut Stage<'a>,
    properties: &'s [BlockProperty],
    block: SpannedIdentifier<'a>,
    list: usize,
    named: u64,
}

impl<'a> Pairs<'a> for BlockPairs<'_, 'a> {
    type Error = BlockError;
    type Resolved = usize;
    type Value = StringSpan;
    const NO_VALUE: NoValueAt = NoValueAt::Cursor;
    const UNCLOSED: UnclosedAt = UnclosedAt::End;

    fn reached(&mut self, step: Reached<usize>, _cursor: usize) {
        let block = self.block.identifier;
        match step {
            Reached::Name { first } => {
                *self.stage = Stage::BlockName {
                    block,
                    list: self.list,
                    first,
                };
            }
            Reached::Key => {}
            Reached::Equals => *self.stage = Stage::BlockEquals,
            Reached::Value { resolved, .. } => {
                *self.stage = Stage::BlockValue {
                    block,
                    property: resolved,
                };
            }
            Reached::AfterValue => {
                *self.stage = Stage::BlockAfterValue {
                    block,
                    list: self.list,
                };
            }
        }
    }

    fn name(&mut self, reader: &Reader<'a>, name: StringSpan) -> Result<usize, BlockError> {
        let text = StringValue::new(reader.input(), name);
        let block = self.block.span;
        let Some(index) = self
            .properties
            .iter()
            .position(|property| text == *property.name)
        else {
            return Err(BlockError::PropertyUnknown { block, name });
        };
        let bit = 1u64
            .checked_shl(u32::try_from(index).unwrap_or(u32::MAX))
            .unwrap_or(0);
        if self.named & bit != 0 {
            return Err(BlockError::PropertyDuplicate {
                name,
                subject: BlockSubject::Block(block),
            });
        }
        self.named |= bit;
        Ok(index)
    }

    fn no_value(&self, name: StringSpan) -> BlockError {
        BlockError::PropertyNoValue {
            name,
            subject: BlockSubject::Block(self.block.span),
        }
    }

    fn value(
        &mut self,
        reader: &mut Reader<'a>,
        name: StringSpan,
        property: usize,
    ) -> Result<StringSpan, SyntaxError<BlockError>> {
        let start = reader.cursor();
        let value = StringArgument::Phrase.read(reader)?;
        let text = StringValue::new(reader.input(), value);
        let valid = self.properties.get(property).is_some_and(|property| {
            property
                .values
                .iter()
                .any(|known| value_text_is(known, text))
        });
        if !valid {
            reader.set_cursor(start);
            return Err(SyntaxError::argument(
                BlockError::PropertyInvalid {
                    block: self.block.span,
                    value,
                    name,
                },
                start,
            ));
        }
        Ok(value)
    }

    fn unclosed(&self) -> BlockError {
        BlockError::PropertyUnclosed
    }
}

struct TagPairs<'s, 'a> {
    stage: &'s mut Stage<'a>,
    tag: SpannedIdentifier<'a>,
    list: usize,
}

impl<'a> Pairs<'a> for TagPairs<'_, 'a> {
    type Error = BlockError;
    type Resolved = ();
    type Value = StringSpan;
    const NO_VALUE: NoValueAt = NoValueAt::NameStart;
    const UNCLOSED: UnclosedAt = UnclosedAt::ValueStart;

    fn reached(&mut self, step: Reached<()>, _cursor: usize) {
        let tag = self.tag.identifier;
        match step {
            Reached::Name { first } => {
                *self.stage = Stage::TagName {
                    tag,
                    list: self.list,
                    first,
                };
            }
            Reached::Value { name, .. } => {
                *self.stage = Stage::TagValue {
                    tag,
                    list: self.list,
                    name,
                };
            }
            Reached::Key | Reached::Equals | Reached::AfterValue => {}
        }
    }

    fn name(&mut self, reader: &Reader<'a>, name: StringSpan) -> Result<(), BlockError> {
        let input = reader.input();
        let text = StringValue::new(input, name);
        let duplicate = entries(input, Some(self.list))
            .take_while(|(earlier, _)| earlier.span.start < name.span.start)
            .any(|(earlier, _)| StringValue::new(input, earlier).chars().eq(text.chars()));
        if duplicate {
            return Err(BlockError::PropertyDuplicate {
                name,
                subject: BlockSubject::Tag(self.tag.span),
            });
        }
        Ok(())
    }

    fn no_value(&self, name: StringSpan) -> BlockError {
        BlockError::PropertyNoValue {
            name,
            subject: BlockSubject::Tag(self.tag.span),
        }
    }

    fn value(
        &mut self,
        reader: &mut Reader<'a>,
        _name: StringSpan,
        (): (),
    ) -> Result<StringSpan, SyntaxError<BlockError>> {
        StringArgument::Phrase.read(reader)
    }

    fn unclosed(&self) -> BlockError {
        BlockError::PropertyUnclosed
    }
}

fn block_list<'a, L: BlockLookup>(
    reader: &mut Reader<'a>,
    lookup: &L,
    block: SpannedIdentifier<'a>,
    stage: &mut Stage<'a>,
) -> Result<(), SyntaxError<BlockError>> {
    let id = block.identifier;
    let list = reader.cursor();
    reader.set_cursor(list + 1);
    let mut pairs = PairList::open(
        reader,
        BlockPairs {
            stage: &mut *stage,
            properties: lookup.block_properties(id).unwrap_or_default(),
            block,
            list,
            named: 0,
        },
    );
    while pairs.next(reader)?.is_some() {}
    *stage = Stage::AfterList(ResourceOrTag::Entry(id));
    Ok(())
}

fn tag_list<'a>(
    reader: &mut Reader<'a>,
    tag: SpannedIdentifier<'a>,
    stage: &mut Stage<'a>,
) -> Result<(), SyntaxError<BlockError>> {
    let list = reader.cursor();
    reader.set_cursor(list + 1);
    let mut pairs = PairList::open(
        reader,
        TagPairs {
            stage: &mut *stage,
            tag,
            list,
        },
    );
    while pairs.next(reader)?.is_some() {}
    *stage = Stage::AfterList(ResourceOrTag::Tag(tag.identifier));
    Ok(())
}

pub(crate) fn read<'a, L: BlockLookup>(
    reader: &mut Reader<'a>,
    lookup: &L,
    stage: &mut Stage<'a>,
) -> Result<BlockPredicate<'a>, SyntaxError<BlockError>> {
    let start = reader.cursor();
    let registry = BLOCK.location();
    let (subject, list) = if reader.accept('#') {
        let tag = read_identifier(reader)?;
        let id = tag.identifier;
        if !lookup.has_tag(registry, id) {
            reader.set_cursor(start);
            return Err(SyntaxError::argument(
                BlockError::BlockTagUnknown(tag.span),
                start,
            ));
        }
        *stage = Stage::AfterSubject(ResourceOrTag::Tag(id));
        let list = (reader.peek() == Some('[')).then(|| reader.cursor());
        if list.is_some() {
            tag_list(reader, tag, stage)?;
        }
        (ResourceOrTag::Tag(id), list)
    } else {
        let block = read_identifier(reader)?;
        let id = block.identifier;
        if !lookup.has_entry(registry, id) {
            reader.set_cursor(start);
            return Err(SyntaxError::argument(
                BlockError::BlockIdInvalid(block.span),
                start,
            ));
        }
        *stage = Stage::AfterSubject(ResourceOrTag::Entry(id));
        let list = (reader.peek() == Some('[')).then(|| reader.cursor());
        if list.is_some() {
            block_list(reader, lookup, block, stage)?;
        }
        (ResourceOrTag::Entry(id), list)
    };
    let data = if reader.peek() == Some('{') {
        *stage = Stage::Data;
        let start = reader.cursor();
        let end = check_compound(reader.input(), start)
            .map_err(|error| SyntaxError::argument(BlockError::Nbt(error), error.position))?;
        reader.set_cursor(end);
        Some(start)
    } else {
        None
    };
    Ok(BlockPredicate {
        subject,
        input: reader.input(),
        list,
        data,
    })
}

impl<L: BlockLookup> Argument<Source<'_, L>> for BlockPredicateArgument {
    type Value<'a> = BlockPredicate<'a>;
    type Error = BlockError;

    fn parse<'a>(
        &self,
        reader: &mut Reader<'a>,
        source: &Source<'_, L>,
    ) -> Result<BlockPredicate<'a>, SyntaxError<BlockError>> {
        read(reader, source.lookup, &mut Stage::Start)
    }
}
