use crate::{OP, read};
use mcrs_command_syntax::{LibraryError, SyntaxError};
use mcrs_minecraft_command_argument::{TimeArgument, TimeError};

#[test]
fn time_reads_a_tick_count_in_its_unit() {
    let at_least_zero = TimeArgument {
        min: 0,
        max: i32::MAX,
    };
    let any = TimeArgument {
        min: i32::MIN,
        max: i32::MAX,
    };
    let low = |ticks, cursor| {
        Err(SyntaxError::argument(
            TimeError::TickCountTooLow { min: 0, ticks },
            cursor,
        ))
    };
    let cases = [
        (at_least_zero, "1d", Ok(24_000)),
        (at_least_zero, "1.5s", Ok(30)),
        (at_least_zero, "0.1d", Ok(2_400)),
        (at_least_zero, "0.5", Ok(1)),
        (any, "-0.5", Ok(0)),
        (at_least_zero, "89478d", Ok(2_147_472_000)),
        (
            at_least_zero,
            "100000d",
            Err(SyntaxError::argument(
                TimeError::TickCountTooHigh {
                    max: i32::MAX,
                    ticks: 2_400_000_000,
                },
                7,
            )),
        ),
        (
            TimeArgument { min: 0, max: 100 },
            "101",
            Err(SyntaxError::argument(
                TimeError::TickCountTooHigh {
                    max: 100,
                    ticks: 101,
                },
                3,
            )),
        ),
        (
            at_least_zero,
            "1D",
            Err(SyntaxError::argument(TimeError::TimeInvalidUnit, 2)),
        ),
        (
            at_least_zero,
            "1e3",
            Err(SyntaxError::argument(TimeError::TimeInvalidUnit, 3)),
        ),
        (at_least_zero, "-1", low(-1, 2)),
        (
            at_least_zero,
            "d",
            Err(SyntaxError::library(LibraryError::ExpectedDouble, 0)),
        ),
    ];
    for (argument, input, expected) in cases {
        assert_eq!(read(&argument, input, &OP).0, expected, "{input}");
    }
}
