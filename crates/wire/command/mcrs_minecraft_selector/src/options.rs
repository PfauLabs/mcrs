use crate::NumericRange;
use crate::criteria::SORTS;
use crate::error::SelectorError;
use crate::invertible::{Invertible, read_negation};
use crate::list_option::{ListOption, TypeTag};
use crate::option_key::{KEYS, Key};
use crate::state::{Next, SelectorResult, State, error, rewind};
use mcrs_command_reader::{
    BoolArgument, NoValueAt, Number, NumberArgument, PairList, Pairs, Reached, Reader,
    StringArgument, StringValue, UnclosedAt,
};
use mcrs_command_syntax::{Span, StringSpan, SyntaxError};
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_snbt::check_compound;

fn read_identifier<'a>(reader: &mut Reader<'a>) -> SelectorResult<ResourceLocation<'a>> {
    let start = reader.cursor();
    let rest = reader.input().get(start..).unwrap_or_default();
    let Ok((identifier, length)) = ResourceLocation::read_prefix(rest) else {
        return error(SelectorError::IdInvalid, start);
    };
    reader.set_cursor(start + length);
    Ok(identifier)
}

fn read_value<'a>(
    reader: &mut Reader<'a>,
    state: &mut State<'a>,
    key: Key,
    key_span: StringSpan,
    visit: &mut impl FnMut(ListOption<'a>),
) -> SelectorResult<Option<TypeTag<'a>>> {
    let inapplicable = SelectorError::OptionsInapplicable(key_span);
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
                return rewind(reader, start, SelectorError::ModeInvalid(word));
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
            let end = check_compound(input, reader.cursor()).map_err(|error| {
                SyntaxError::argument(SelectorError::Nbt(error), error.position)
            })?;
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
            let id_start = reader.cursor();
            let id = read_identifier(reader)?;
            let span = Span::new(id_start, reader.cursor());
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
    type Error = SelectorError;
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

    fn name(&mut self, reader: &Reader<'a>, name: StringSpan) -> Result<Key, SelectorError> {
        let text = StringValue::new(reader.input(), name);
        let Some(key) = KEYS
            .iter()
            .find(|entry| text == entry.name)
            .map(|entry| entry.key)
        else {
            return Err(SelectorError::OptionsUnknown(name));
        };
        if !self.state.available(key) {
            return Err(SelectorError::OptionsInapplicable(name));
        }
        Ok(key)
    }

    fn no_value(&self, name: StringSpan) -> SelectorError {
        SelectorError::OptionsValueless(name)
    }

    fn value(
        &mut self,
        reader: &mut Reader<'a>,
        name: StringSpan,
        key: Key,
    ) -> SelectorResult<Option<TypeTag<'a>>> {
        read_value(reader, self.state, key, name, self.visit)
    }

    fn unclosed(&self) -> SelectorError {
        SelectorError::OptionsUnterminated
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
    visit_options(&mut reader, &mut State::default(), &mut |option| {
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
            return rewind(reader, start, SelectorError::OptionsInapplicable(pair.name));
        }
    }
    state.stop_at(Next::Nothing, reader.cursor());
    Ok(())
}

fn read_map(
    reader: &mut Reader<'_>,
    key: fn(&mut Reader<'_>) -> SelectorResult<()>,
    value: fn(&mut Reader<'_>) -> SelectorResult<()>,
) -> SelectorResult<bool> {
    reader.expect('{')?;
    reader.skip_whitespace();
    let mut empty = true;
    while reader.peek().is_some() && reader.peek() != Some('}') {
        empty = false;
        reader.skip_whitespace();
        key(reader)?;
        reader.skip_whitespace();
        reader.expect('=')?;
        reader.skip_whitespace();
        value(reader)?;
        reader.skip_whitespace();
        reader.accept(',');
    }
    reader.expect('}')?;
    Ok(empty)
}

fn read_unquoted_key(reader: &mut Reader<'_>) -> SelectorResult<()> {
    StringArgument::Word.read(reader)?;
    Ok(())
}

fn read_progress(reader: &mut Reader<'_>) -> SelectorResult<()> {
    let read_bool = |reader: &mut Reader<'_>| BoolArgument::read(reader).map(drop);
    if reader.peek() == Some('{') {
        read_map(reader, read_unquoted_key, read_bool).map(drop)
    } else {
        read_bool(reader)
    }
}

fn read_scalar(reader: &mut Reader<'_>, state: &mut State<'_>, key: Key) -> SelectorResult<()> {
    let start = reader.cursor();
    let input = reader.input();
    let criteria = &mut state.criteria;
    match key {
        Key::Distance => {
            let bounds = read_bounds::<f64>(reader)?;
            if is_negative(&bounds) {
                return rewind(reader, start, SelectorError::DistanceNegative);
            }
            criteria.distance = Some(bounds);
            criteria.world_limited = true;
        }
        Key::Level => {
            let bounds = read_bounds::<i32>(reader)?;
            if is_negative(&bounds) {
                return rewind(reader, start, SelectorError::LevelNegative);
            }
            criteria.level = Some(bounds);
            criteria.includes_entities = false;
        }
        Key::X | Key::Y | Key::Z | Key::Dx | Key::Dy | Key::Dz => {
            let value = NumberArgument::<f64>::read(reader)?;
            let slot = match key {
                Key::X => &mut criteria.origin[0],
                Key::Y => &mut criteria.origin[1],
                Key::Z => &mut criteria.origin[2],
                Key::Dx => &mut criteria.size[0],
                Key::Dy => &mut criteria.size[1],
                _ => &mut criteria.size[2],
            };
            *slot = Some(value);
            criteria.world_limited = true;
        }
        Key::XRotation => criteria.x_rotation = Some(read_bounds::<f32>(reader)?),
        Key::YRotation => criteria.y_rotation = Some(read_bounds::<f32>(reader)?),
        Key::Limit => {
            let limit = NumberArgument::<i32>::read(reader)?;
            if limit < 1 {
                return rewind(reader, start, SelectorError::LimitTooSmall);
            }
            criteria.max_results = u32::try_from(limit).ok();
            state.limit_set = true;
        }
        Key::Sort => {
            let word = StringArgument::Word.read(reader)?.span;
            let text = word.text(input);
            let Some(order) = SORTS
                .iter()
                .find(|(name, _)| *name == text)
                .map(|&(_, order)| order)
            else {
                return rewind(reader, start, SelectorError::SortIrreversible(word));
            };
            criteria.order = order;
            state.sort_set = true;
        }
        _ => {}
    }
    Ok(())
}

fn read_type<'a>(
    reader: &mut Reader<'a>,
    state: &mut State<'a>,
    key_span: StringSpan,
    visit: &mut impl FnMut(ListOption<'a>),
) -> SelectorResult<Option<TypeTag<'a>>> {
    let inapplicable = SelectorError::OptionsInapplicable(key_span);
    let start = reader.cursor();
    let negated = read_negation(reader);
    reader.skip_whitespace();
    if reader.accept('#') {
        reader.skip_whitespace();
        if state.types == Invertible::Single {
            return rewind(reader, start, inapplicable);
        }
        let tag = read_identifier(reader)?;
        state.types = Invertible::Multiple;
        visit(ListOption::TypeTag { tag, negated });
        return Ok(Some(TypeTag { tag, start }));
    }
    if !state.types.allows(negated) {
        return rewind(reader, start, inapplicable);
    }
    let id_start = reader.cursor();
    let identifier = read_identifier(reader)?;
    let span = Span::new(id_start, reader.cursor());
    let Some(entity_type) = entity_type(identifier) else {
        return rewind(reader, start, SelectorError::TypeInvalid(span));
    };
    if !negated {
        state.criteria.type_limit = Some(entity_type);
        if entity_type == EntityType::Player {
            state.criteria.includes_entities = false;
        }
    }
    state.types = Invertible::after(negated);
    visit(ListOption::Type {
        entity_type,
        negated,
    });
    Ok(None)
}

fn entity_type(id: ResourceLocation<'_>) -> Option<EntityType> {
    EntityType::ALL
        .iter()
        .copied()
        .find(|entity_type| id == entity_type.as_static_str())
}

pub(crate) trait BoundNumber: Number {
    const SWAPPABLE: bool;
}

impl BoundNumber for i32 {
    const SWAPPABLE: bool = false;
}

impl BoundNumber for f64 {
    const SWAPPABLE: bool = false;
}

impl BoundNumber for f32 {
    const SWAPPABLE: bool = true;
}

fn range_follows(reader: &Reader<'_>) -> bool {
    let mut ahead = *reader;
    ahead.accept('.') && ahead.accept('.')
}

fn bound_token(reader: &mut Reader<'_>) -> Span {
    let start = reader.cursor();
    while let Some(c) = reader.peek() {
        if range_follows(reader) || !matches!(c, '0'..='9' | '-' | '.') {
            break;
        }
        reader.accept(c);
    }
    Span::new(start, reader.cursor())
}

fn parse_bound<T: BoundNumber>(
    input: &str,
    token: Span,
    start: usize,
) -> SelectorResult<Option<T>> {
    if token.is_empty() {
        return Ok(None);
    }
    let mut reader = Reader::at(input.get(..token.end).unwrap_or_default(), token.start);
    NumberArgument::<T>::read::<SelectorError>(&mut reader)
        .ok()
        .filter(|_| reader.peek().is_none())
        .map(Some)
        .ok_or(SyntaxError::library(T::invalid(token), start))
}

fn read_bounds<T: BoundNumber>(reader: &mut Reader<'_>) -> SelectorResult<NumericRange<T>> {
    let start = reader.cursor();
    if reader.peek().is_none() {
        return error(SelectorError::RangeEmpty, reader.cursor());
    }
    let first = bound_token(reader);
    let second = if range_follows(reader) {
        reader.set_cursor(reader.cursor() + 2);
        bound_token(reader)
    } else {
        first
    };
    if first.is_empty() && second.is_empty() {
        return rewind(reader, start, SelectorError::RangeEmpty);
    }
    let input = reader.input();
    let (min, max) = parse_bound::<T>(input, first, start)
        .and_then(|min| Ok((min, parse_bound::<T>(input, second, start)?)))
        .inspect_err(|_| reader.set_cursor(start))?;
    if let (Some(min), Some(max)) = (min, max)
        && !T::SWAPPABLE
        && min > max
    {
        return rewind(reader, start, SelectorError::RangeSwapped);
    }
    Ok(NumericRange { min, max })
}

fn is_negative<T: Copy + PartialOrd + Default>(bounds: &NumericRange<T>) -> bool {
    let zero = T::default();
    bounds.min.is_some_and(|v| v < zero) || bounds.max.is_some_and(|v| v < zero)
}
