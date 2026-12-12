use core::fmt;
use mcrs_minecraft_command::ErrorText;
use mcrs_minecraft_text::Text;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TimeError {
    TimeInvalidUnit,
    TickCountTooLow { min: i32, ticks: i64 },
    TickCountTooHigh { max: i32, ticks: i64 },
}

impl fmt::Display for TimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TimeError::TimeInvalidUnit => f.write_str("invalid time unit"),
            TimeError::TickCountTooLow { min, ticks } => {
                write!(f, "tick count {ticks} is below {min}")
            }
            TimeError::TickCountTooHigh { max, ticks } => {
                write!(f, "tick count {ticks} is above {max}")
            }
        }
    }
}

impl core::error::Error for TimeError {}

impl ErrorText for TimeError {
    fn text(&self, _: &str) -> Text {
        match *self {
            TimeError::TimeInvalidUnit => Text::translate("argument.time.invalid_unit", vec![]),
            TimeError::TickCountTooLow { min, ticks } => Text::translate_args(
                "argument.time.tick_count_too_low",
                vec![min.into(), ticks.into()],
            ),
            TimeError::TickCountTooHigh { max, ticks } => Text::translate_args(
                "argument.time.tick_count_too_high",
                vec![max.into(), ticks.into()],
            ),
        }
    }
}
