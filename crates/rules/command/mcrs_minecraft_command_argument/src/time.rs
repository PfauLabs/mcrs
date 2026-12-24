use crate::resource::{ResourceArgument, ResourceLocationArgument};
use crate::time_error::TimeError;
use crate::time_lookup::TimeLookup;
use mcrs_command::ContextView;
use mcrs_command_graph::NodeId;
use mcrs_command_reader::{Argument, ArgumentType, NumberArgument, Reader, StringArgument};
use mcrs_command_syntax::{SuggestionBuilder, SyntaxError};
use mcrs_minecraft_command::{Lookup, ResourceError, Source, identifier_matches, text_matches};
use mcrs_minecraft_resource::ResourceLocation;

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

enum SelectedClock<'i> {
    Default,
    Named(ResourceLocation<'i>),
    Unread,
}

impl<'i> SelectedClock<'i> {
    fn read(input: &'i str, context: &ContextView<'_>, clock: Option<NodeId>) -> Self {
        let Some(clock) = clock else {
            return SelectedClock::Default;
        };
        context
            .nodes()
            .find(|&(node, _)| node == clock)
            .and_then(|(_, span)| ResourceLocation::read(span.text(input)).ok())
            .map_or(SelectedClock::Unread, SelectedClock::Named)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeMarkerArgument {
    pub clock: Option<NodeId>,
}

impl TimeMarkerArgument {
    pub fn suggest<'t, L: TimeLookup, T>(
        &self,
        source: &'t Source<'_, L>,
        context: &ContextView<'_>,
        builder: &mut SuggestionBuilder<'t, '_, T>,
    ) {
        let clock = match SelectedClock::read(builder.input(), context, self.clock) {
            SelectedClock::Default => None,
            SelectedClock::Named(clock) => Some(clock),
            SelectedClock::Unread => return,
        };
        let markers = source.lookup.suggested_time_markers(clock);
        builder.suggest_matching(markers, identifier_matches);
    }
}

impl ArgumentType for TimeMarkerArgument {
    type Value<'a> = ResourceLocation<'a>;
    type Error = ResourceError;
}

impl<S> Argument<S> for TimeMarkerArgument {
    fn parse<'a>(
        &self,
        reader: &mut Reader<'a>,
        source: &S,
    ) -> Result<ResourceLocation<'a>, SyntaxError<ResourceError>> {
        ResourceLocationArgument.parse(reader, source)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelineArgument {
    pub clock: Option<NodeId>,
}

impl TimelineArgument {
    pub const RESOURCE: ResourceArgument = ResourceArgument {
        registry: mcrs_minecraft_resource::rl!("minecraft:timeline"),
    };

    pub fn suggest<'t, L: TimeLookup, T>(
        &self,
        source: &'t Source<'_, L>,
        context: &ContextView<'_>,
        builder: &mut SuggestionBuilder<'t, '_, T>,
    ) {
        let clock = match SelectedClock::read(builder.input(), context, self.clock) {
            SelectedClock::Default => None,
            SelectedClock::Named(clock) => Some(clock),
            SelectedClock::Unread => return,
        };
        let timelines = source.lookup.timelines_of_clock(clock);
        builder.suggest_matching(timelines, identifier_matches);
    }
}

impl ArgumentType for TimelineArgument {
    type Value<'a> = ResourceLocation<'a>;
    type Error = ResourceError;
}

impl<L: Lookup> Argument<Source<'_, L>> for TimelineArgument {
    fn parse<'a>(
        &self,
        reader: &mut Reader<'a>,
        source: &Source<'_, L>,
    ) -> Result<ResourceLocation<'a>, SyntaxError<ResourceError>> {
        Self::RESOURCE.parse(reader, source)
    }
}
