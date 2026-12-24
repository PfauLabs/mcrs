use crate::time_error::TimeError;
use mcrs_command_reader::{Argument, ArgumentType, NumberArgument, Reader, StringArgument};
use mcrs_command_syntax::{SuggestionBuilder, SyntaxError};
use mcrs_minecraft_command::text_matches;

const TICKS_PER_DAY: f64 = 24_000.0;
const TICKS_PER_SECOND: f64 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeArgument {
    pub min: i32,
    pub max: i32,
}

impl TimeArgument {
    pub fn suggest<T>(builder: &mut SuggestionBuilder<'_, '_, T>) {
        let mut reader = Reader::at(builder.input(), builder.start());
        if NumberArgument::<f64>::read::<()>(&mut reader).is_err() {
            return;
        }
        builder
            .at(reader.cursor())
            .suggest_matching(["d", "s", "t"], text_matches);
    }
}

fn round_ticks(product: f64) -> i64 {
    (product + 0.5).floor() as i64
}

impl ArgumentType for TimeArgument {
    type Value<'a> = i32;
    type Error = TimeError;
}

impl<S> Argument<S> for TimeArgument {
    fn parse(&self, reader: &mut Reader<'_>, _: &S) -> Result<i32, SyntaxError<TimeError>> {
        let value = NumberArgument::<f64>::read(reader)?;
        let unit = StringArgument::Word.read(reader)?.span;
        let per_unit = match unit.text(reader.input()) {
            "d" => TICKS_PER_DAY,
            "s" => TICKS_PER_SECOND,
            "t" | "" => 1.0,
            _ => {
                return Err(SyntaxError::argument(
                    TimeError::TimeInvalidUnit,
                    reader.cursor(),
                ));
            }
        };
        let ticks = round_ticks(value * per_unit);
        let error = if ticks < i64::from(self.min) {
            TimeError::TickCountTooLow {
                min: self.min,
                ticks,
            }
        } else if ticks > i64::from(self.max) {
            TimeError::TickCountTooHigh {
                max: self.max,
                ticks,
            }
        } else {
            return Ok(i32::try_from(ticks).unwrap_or(self.max));
        };
        Err(SyntaxError::argument(error, reader.cursor()))
    }
}
