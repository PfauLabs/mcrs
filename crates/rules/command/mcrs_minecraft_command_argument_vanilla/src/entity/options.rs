use super::bounds::read_bounds;
use super::error::EntityError;
use super::invertible::{Invertible, read_negation};
use super::list_option::ListOption;
use super::option_key::{KEYS, Key};
use super::option_map::{read_map, read_progress, read_unquoted_key};
use super::scalar_option::read_scalar;
use super::state::{Next, SelectorResult, State, rewind};
use super::type_option::{TypeTag, read_type};
use crate::pair_list::{NoValueAt, PairList, Pairs, Reached, UnclosedAt};
use mcrs_command_reader::{Reader, StringArgument, StringValue};
use mcrs_command_syntax::{StringSpan, SyntaxError};
use mcrs_minecraft_command::{SpannedIdentifier, read_identifier};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_snbt::check_compound;

fn read_value<'a>(
    reader: &mut Reader<'a>,
    state: &mut State<'a>,
    key: Key,
    key_span: StringSpan,
    visit: &mut impl FnMut(ListOption<'a>),
) -> SelectorResult<Option<TypeTag<'a>>> {
    let inapplicable = EntityError::OptionsInapplicable(key_span);
    let start = reader.cursor();
    let input = reader.input();
    let criteria = &mut state.criteria;
    match key {
        Key::Name => {
            let negated = read_negation(reader);
            let name = StringArgument::Phrase.read(reader)?;
            if !state.names.allows(negated) {
                return rewind(reader, start, inapplicable);
            }
            state.names = Invertible::after(negated);
            visit(ListOption::Name {
                name: StringValue::new(input, name),
                negated,
            });
        }
        Key::GameMode => {
            let negated = read_negation(reader);
            if !state.modes.allows(negated) {
                return rewind(reader, start, inapplicable);
            }
            let word = StringArgument::Word.read(reader)?.span;
            let Ok(mode) = word.text(input).parse::<GameMode>() else {
                return rewind(reader, start, EntityError::ModeInvalid(word));
            };
            criteria.includes_entities = false;
            state.modes = Invertible::after(negated);
            visit(ListOption::GameMode { mode, negated });
        }
        Key::Team => {
            let negated = read_negation(reader);
            let team = StringArgument::Word.read(reader)?.span;
            if !state.teams.allows(negated) {
                return rewind(reader, start, inapplicable);
            }
            state.teams = Invertible::after(negated);
            visit(ListOption::Team {
                team: team.text(input),
                negated,
            });
        }
        Key::Type => return read_type(reader, state, key_span, visit),
        Key::Tag => {
            let negated = read_negation(reader);
            let tag = StringArgument::Word.read(reader)?.span;
            visit(ListOption::Tag {
                tag: tag.text(input),
                negated,
            });
        }
        Key::Nbt => {
            let negated = read_negation(reader);
            reader.skip_whitespace();
            let end = check_compound(input, reader.cursor())
                .map_err(|error| SyntaxError::argument(EntityError::Nbt(error), error.position))?;
            reader.set_cursor(end);
            visit(ListOption::Nbt { negated });
        }
        Key::Scores => {
            let empty = read_map(reader, read_unquoted_key, |reader| {
                read_bounds::<i32>(reader).map(drop)
            })?;
            state.scores_set = true;
            visit(ListOption::Scores { empty });
        }
        Key::Advancements => {
            let empty = read_map(
                reader,
                |reader| read_identifier(reader).map(drop),
                read_progress,
            )?;
            if !empty {
                state.criteria.includes_entities = false;
            }
            state.advancements_set = true;
            visit(ListOption::Advancements { empty });
        }
        Key::Predicate => {
            read_negation(reader);
            let SpannedIdentifier {
                identifier: id,
                span,
            } = read_identifier(reader)?;
            visit(ListOption::Predicate { id, span });
        }
        _ => read_scalar(reader, state, key)?,
    }
    Ok(None)
}

struct OptionPairs<'s, 'a, F> {
    state: &'s mut State<'a>,
    visit: &'s mut F,
}

impl<'a, F: FnMut(ListOption<'a>)> Pairs<'a> for OptionPairs<'_, 'a, F> {
    type Error = EntityError;
    type Resolved = Key;
    type Value = Option<TypeTag<'a>>;
    const NO_VALUE: NoValueAt = NoValueAt::NameStart;
    const UNCLOSED: UnclosedAt = UnclosedAt::End;

    fn reached(&mut self, step: Reached<Key>, cursor: usize) {
        let next = match step {
            Reached::Name { .. } | Reached::Key => Next::Key,
            Reached::Equals => return,
            Reached::Value { resolved, .. } => match resolved {
                Key::Sort => Next::Sort,
                Key::GameMode => Next::GameMode,
                Key::Type => Next::Type,
                _ => Next::Nothing,
            },
            Reached::AfterValue => Next::AfterValue,
        };
        self.state.stop_at(next, cursor);
    }

    fn name(&mut self, reader: &Reader<'a>, name: StringSpan) -> Result<Key, EntityError> {
        let text = StringValue::new(reader.input(), name);
        let Some(key) = KEYS
            .iter()
            .find(|entry| text == entry.name)
            .map(|entry| entry.key)
        else {
            return Err(EntityError::OptionsUnknown(name));
        };
        if !self.state.available(key) {
            return Err(EntityError::OptionsInapplicable(name));
        }
        Ok(key)
    }

    fn no_value(&self, name: StringSpan) -> EntityError {
        EntityError::OptionsValueless(name)
    }

    fn value(
        &mut self,
        reader: &mut Reader<'a>,
        name: StringSpan,
        key: Key,
    ) -> SelectorResult<Option<TypeTag<'a>>> {
        read_value(reader, self.state, key, name, self.visit)
    }

    fn unclosed(&self) -> EntityError {
        EntityError::OptionsUnterminated
    }
}

pub(crate) fn visit_options<'a>(
    reader: &mut Reader<'a>,
    state: &mut State<'a>,
    visit: &mut impl FnMut(ListOption<'a>),
) {
    let mut pairs = PairList::open(reader, OptionPairs { state, visit });
    while matches!(pairs.next(reader), Ok(Some(_))) {}
}

fn type_tag_seen(
    input: &str,
    options_start: usize,
    before: usize,
    tag: ResourceLocation<'_>,
) -> bool {
    let prefix = input.get(..before).unwrap_or_default();
    let mut reader = Reader::at(prefix, options_start);
    let mut seen = false;
    visit_options(&mut reader, &mut State::new(), &mut |option| {
        if let ListOption::TypeTag { tag: read, .. } = option {
            seen |= read == tag;
        }
    });
    seen
}

pub(crate) fn read_options<'a>(
    reader: &mut Reader<'a>,
    state: &mut State<'a>,
) -> SelectorResult<()> {
    let options_start = reader.cursor();
    let mut ignore = |_: ListOption<'a>| {};
    let mut pairs = PairList::open(
        reader,
        OptionPairs {
            state: &mut *state,
            visit: &mut ignore,
        },
    );
    while let Some(pair) = pairs.next(reader)? {
        if let Some(TypeTag { tag, start }) = pair.value
            && type_tag_seen(reader.input(), options_start, start, tag)
        {
            return rewind(reader, start, EntityError::OptionsInapplicable(pair.name));
        }
    }
    state.stop_at(Next::Nothing, reader.cursor());
    Ok(())
}
