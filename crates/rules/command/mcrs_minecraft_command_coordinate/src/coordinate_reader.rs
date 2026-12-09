use crate::coordinates::Coordinates;
use crate::coordinates_error::CoordinatesError;
use crate::world_coordinate::WorldCoordinate;
use mcrs_command_reader::{NumberArgument, Reader};
use mcrs_command_syntax::{
    LibraryError, SEPARATOR, Span, SuggestionBuilder, SuggestionText, SyntaxError,
};

pub(crate) fn read_axis(
    reader: &mut Reader<'_>,
    missing: CoordinatesError,
    expected: LibraryError,
    absolute: impl FnOnce(&mut Reader<'_>) -> Result<f64, SyntaxError<CoordinatesError>>,
) -> Result<WorldCoordinate, SyntaxError<CoordinatesError>> {
    if reader.peek() == Some('^') {
        return Err(SyntaxError::argument(
            CoordinatesError::PosMixed,
            reader.cursor(),
        ));
    }
    if reader.peek().is_none() {
        return Err(SyntaxError::argument(missing, reader.cursor()));
    }
    if reader.accept('~') {
        let value = if reader.peek().is_none() || reader.peek() == Some(SEPARATOR) {
            0.0
        } else {
            NumberArgument::<f64>::read(reader)?
        };
        return Ok(WorldCoordinate {
            value,
            relative: true,
        });
    }
    if reader.peek() == Some(SEPARATOR) {
        return Err(SyntaxError::library(expected, reader.cursor()));
    }
    Ok(WorldCoordinate {
        value: absolute(reader)?,
        relative: false,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Centre {
    Block,
    Exact,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Completeness {
    Full,
    Partial,
}

pub(crate) fn read_world(
    reader: &mut Reader<'_>,
    centre: Centre,
) -> Result<WorldCoordinate, SyntaxError<CoordinatesError>> {
    read_axis(
        reader,
        CoordinatesError::PosMissingDouble,
        LibraryError::ExpectedDouble,
        |reader| {
            let start = reader.cursor();
            let value = NumberArgument::<f64>::read(reader)?;
            Ok(
                if centre == Centre::Block
                    && !Span::new(start, reader.cursor())
                        .text(reader.input())
                        .contains('.')
                {
                    value + 0.5
                } else {
                    value
                },
            )
        },
    )
}

pub(crate) fn separator(
    reader: &mut Reader<'_>,
    start: usize,
    error: CoordinatesError,
) -> Result<(), SyntaxError<CoordinatesError>> {
    if reader.accept(SEPARATOR) {
        Ok(())
    } else {
        reader.set_cursor(start);
        Err(SyntaxError::argument(error, start))
    }
}

pub(crate) fn read_axes<T: Copy, const AXES: usize>(
    reader: &mut Reader<'_>,
    completeness: Completeness,
    incomplete: CoordinatesError,
    unread: T,
    mut read_axis: impl FnMut(&mut Reader<'_>, usize) -> Result<T, SyntaxError<CoordinatesError>>,
) -> Result<[T; AXES], SyntaxError<CoordinatesError>> {
    let start = reader.cursor();
    let mut values = [unread; AXES];
    for (axis, value) in values.iter_mut().enumerate() {
        if axis > 0 {
            if completeness == Completeness::Partial && reader.peek().is_none() {
                break;
            }
            separator(reader, start, incomplete)?;
        }
        *value = read_axis(reader, axis)?;
    }
    Ok(values)
}

pub(crate) fn read_local<const AXES: usize>(
    reader: &mut Reader<'_>,
    completeness: Completeness,
    incomplete: CoordinatesError,
) -> Result<[f64; AXES], SyntaxError<CoordinatesError>> {
    let start = reader.cursor();
    read_axes(reader, completeness, incomplete, 0.0, |reader, _| {
        if reader.peek().is_none() {
            return Err(SyntaxError::argument(
                CoordinatesError::PosMissingDouble,
                reader.cursor(),
            ));
        }
        if !reader.accept('^') {
            reader.set_cursor(start);
            return Err(SyntaxError::argument(CoordinatesError::PosMixed, start));
        }
        if reader.peek().is_none() || reader.peek() == Some(SEPARATOR) {
            Ok(0.0)
        } else {
            NumberArgument::<f64>::read(reader)
        }
    })
}

pub(crate) fn read_coordinates(
    reader: &mut Reader<'_>,
    completeness: Completeness,
    axis: impl FnMut(&mut Reader<'_>, usize) -> Result<WorldCoordinate, SyntaxError<CoordinatesError>>,
) -> Result<Coordinates, SyntaxError<CoordinatesError>> {
    if reader.peek() == Some('^') {
        return read_local(reader, completeness, CoordinatesError::Pos3dIncomplete)
            .map(Coordinates::Local);
    }
    let unread = WorldCoordinate {
        value: 0.0,
        relative: true,
    };
    read_axes(
        reader,
        completeness,
        CoordinatesError::Pos3dIncomplete,
        unread,
        axis,
    )
    .map(Coordinates::World)
}

pub(crate) fn suggest_coordinates<T>(
    builder: &mut SuggestionBuilder<'_, '_, T>,
    reads: impl Fn(&mut Reader<'_>) -> bool,
) {
    let remaining = builder.remaining();
    let trimmed = remaining.strip_suffix(SEPARATOR).unwrap_or(remaining);
    if !trimmed.is_empty() && !reads(&mut Reader::at(trimmed, 0)) {
        return;
    }
    let [one, two, three] = if remaining.starts_with('^') {
        ["^", " ^", " ^ ^"]
    } else {
        ["~", " ~", " ~ ~"]
    };
    match trimmed.split(SEPARATOR).count() {
        _ if trimmed.is_empty() => {
            builder.suggest(SuggestionText::new(one), None);
            builder.suggest(SuggestionText::concat(one, two), None);
            builder.suggest(SuggestionText::concat(one, three), None);
        }
        1 => {
            builder.suggest(SuggestionText::concat(trimmed, two), None);
            builder.suggest(SuggestionText::concat(trimmed, three), None);
        }
        2 => builder.suggest(SuggestionText::concat(trimmed, two), None),
        _ => {}
    }
}

pub(crate) fn suggest_plane<T>(
    builder: &mut SuggestionBuilder<'_, '_, T>,
    reads: impl Fn(&mut Reader<'_>) -> bool,
) {
    let remaining = builder.remaining();
    let trimmed = remaining.strip_suffix(SEPARATOR).unwrap_or(remaining);
    if !trimmed.is_empty() && !reads(&mut Reader::at(trimmed, 0)) {
        return;
    }
    let [one, two] = if remaining.starts_with('^') {
        ["^", " ^"]
    } else {
        ["~", " ~"]
    };
    match trimmed.split(SEPARATOR).count() {
        _ if trimmed.is_empty() => {
            builder.suggest(SuggestionText::new(one), None);
            builder.suggest(SuggestionText::concat(one, two), None);
        }
        1 => builder.suggest(SuggestionText::concat(trimmed, two), None),
        _ => {}
    }
}

pub(crate) fn read_block(
    reader: &mut Reader<'_>,
) -> Result<WorldCoordinate, SyntaxError<CoordinatesError>> {
    read_axis(
        reader,
        CoordinatesError::PosMissingInt,
        LibraryError::ExpectedInt,
        |reader| {
            Ok(f64::from(NumberArgument::<i32>::read::<CoordinatesError>(
                reader,
            )?))
        },
    )
}
