use bevy_app::App;
use bevy_ecs::prelude::*;
use mcrs_command_reader::FloatArgument;
use mcrs_minecraft_command::{CommandLevel, identifier_matches};
use mcrs_minecraft_command_argument::{ResourceArgument, ResourceLocationArgument, TimeArgument};
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_effects::{
    Ask, CommandOutput, EffectQueue, Feedback, Input, NodeCall as Call, Optional,
};
use mcrs_minecraft_command_registry::DimensionClock;
use mcrs_minecraft_engine_bus::{EditClock, GameTime};
use mcrs_minecraft_environment::{ClockEdit, ClockTime, ClockTimeMarker, WorldClocks};
use mcrs_minecraft_environment_key::registry_keys::{TIMELINE, WORLD_CLOCK, WorldClock};
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_text::{Text, TranslateArg};
use mcrs_minecraft_vanilla_command_set::{VanillaContext, VanillaNode, VanillaNodesExt};

const SET_TIME: TimeArgument = TimeArgument {
    min: 0,
    max: i32::MAX,
};
const ADD_TIME: TimeArgument = TimeArgument {
    min: i32::MIN,
    max: i32::MAX,
};
const RATE: FloatArgument = FloatArgument {
    min: 1.0e-5,
    max: 1000.0,
};
const CLOCK: ResourceArgument = ResourceArgument {
    registry: WORLD_CLOCK.location(),
};
const TIMELINE_NAME: ResourceArgument = ResourceArgument {
    registry: TIMELINE.location(),
};
const WRAP: i64 = i32::MAX as i64;

struct ClockChange<'a> {
    clock: Option<ResourceLocation<'a>>,
    change: Change<'a>,
}

enum Change<'a> {
    Set(i32),
    SetMarker(ResourceLocation<'a>),
    Add(i32),
    Pause,
    Resume,
    Rate(f32),
}

impl Input for ClockChange<'_> {
    type At<'a> = ClockChange<'a>;
}

struct ClockQuery<'a> {
    clock: Option<ResourceLocation<'a>>,
    query: Queried<'a>,
}

enum Queried<'a> {
    Time,
    Timeline(ResourceLocation<'a>),
    Repetition(ResourceLocation<'a>),
}

impl Input for ClockQuery<'_> {
    type At<'a> = ClockQuery<'a>;
}

pub(crate) fn add(app: &mut App) {
    app.add_command("time", |time| {
        let mut time = time.requires(CommandLevel::Gamemasters);
        clock_tree(time.here().absent::<ResourceArgument>());
        clock_tree(time.literal("of").arg("clock", CLOCK).optional());
        time.literal("query")
            .literal("gametime")
            .in_any_world()
            .runs(game_time);
    });
}

fn clock_tree(mut root: VanillaNode<(Optional<ResourceArgument>,)>) {
    let mut set = root.literal("set");
    set.arg("time", SET_TIME)
        .runs_with(change_clock, |(clock, ticks), _| ClockChange {
            clock,
            change: Change::Set(ticks),
        });
    set.arg("timemarker", ResourceLocationArgument)
        .suggests_with(markers, |(clock,), _| clock)
        .runs_with(change_clock, |(clock, marker), _| ClockChange {
            clock,
            change: Change::SetMarker(marker),
        });
    root.literal("add")
        .arg("time", ADD_TIME)
        .runs_with(change_clock, |(clock, ticks), _| ClockChange {
            clock,
            change: Change::Add(ticks),
        });
    root.literal("pause")
        .runs_with(change_clock, |(clock,), _| ClockChange {
            clock,
            change: Change::Pause,
        });
    root.literal("resume")
        .runs_with(change_clock, |(clock,), _| ClockChange {
            clock,
            change: Change::Resume,
        });
    root.literal("rate")
        .arg("rate", RATE)
        .runs_with(change_clock, |(clock, rate), _| ClockChange {
            clock,
            change: Change::Rate(rate),
        });
    let mut query = root.literal("query");
    query
        .literal("time")
        .runs_with(query_clock, |(clock,), _| ClockQuery {
            clock,
            query: Queried::Time,
        });
    query
        .arg("timeline", TIMELINE_NAME)
        .suggests_with(timelines, |(clock,), _| clock)
        .runs_with(query_clock, |(clock, timeline), _| ClockQuery {
            clock,
            query: Queried::Timeline(timeline),
        })
        .literal("repetition")
        .runs_with(query_clock, |(clock, timeline), _| ClockQuery {
            clock,
            query: Queried::Repetition(timeline),
        });
}

fn markers(mut ask: Ask<Option<ResourceLocation>>, context: VanillaContext) {
    let registries = context.lookup().registry_lookup();
    let markers = registries.suggested_time_markers(ask.input);
    ask.matching(identifier_matches).suggest_all(markers);
}

fn timelines(mut ask: Ask<Option<ResourceLocation>>, context: VanillaContext) {
    let registries = context.lookup().registry_lookup();
    let timelines = registries.timelines_of_clock(ask.input);
    ask.matching(identifier_matches).suggest_all(timelines);
}

fn wrapped(value: i64) -> i32 {
    i32::try_from(value % WRAP).unwrap_or_default()
}

fn time_marker(
    context: &VanillaContext,
    clock: Id<WorldClock>,
    name: ResourceLocation<'_>,
) -> Option<ClockTimeMarker> {
    context
        .lookup()
        .registry_lookup()
        .timelines(Some(clock))
        .find_map(|(_, timeline)| {
            let (_, marker) = timeline
                .time_markers
                .iter()
                .find(|(id, _)| name == id.as_str())?;
            Some(ClockTimeMarker {
                ticks: marker.ticks,
                period_ticks: timeline.period_ticks,
                show_in_commands: marker.show_in_commands,
            })
        })
}

struct Clock<'c, 'w, 's> {
    context: &'c VanillaContext<'w, 's>,
    id: Id<WorldClock>,
    state: ClockTime,
}

struct Changed {
    edit: ClockEdit,
    message: Text,
    result: i32,
}

impl Clock<'_, '_, '_> {
    fn name(&self) -> TranslateArg {
        self.context
            .lookup()
            .registry_lookup()
            .clock_name(self.id)
            .map(ToString::to_string)
            .unwrap_or_default()
            .into()
    }

    fn args(&self, value: Option<TranslateArg>) -> Vec<TranslateArg> {
        [self.name()].into_iter().chain(value).collect()
    }

    fn change(&self, change: Change) -> Result<Changed, CommandFailure> {
        let changed = |edit, key, value: Option<TranslateArg>, result| Changed {
            edit,
            message: Text::translate_args(key, self.args(value)),
            result,
        };
        let refused = |key, value: Option<TranslateArg>| {
            Err(CommandFailure::translate(key, self.args(value)))
        };
        let total = self.state.total_ticks;
        Ok(match change {
            Change::Set(ticks) if total == i64::from(ticks) => {
                return refused("commands.time.set.already_at_time", Some(ticks.into()));
            }
            Change::Set(ticks) => changed(
                ClockEdit::SetTotalTicks(i64::from(ticks)),
                "commands.time.set.absolute",
                Some(ticks.into()),
                ticks,
            ),
            Change::SetMarker(id) => {
                let Some(marker) = time_marker(self.context, self.id, id) else {
                    return Err(CommandFailure::translate(
                        "commands.time.no_time_marker_found",
                        vec![id.to_string().into(), self.name()],
                    ));
                };
                let id = Some(id.to_string().into());
                if marker.occurs_at(total) {
                    return refused("commands.time.set.already_at_time_marker", id);
                }
                let next = marker.next_after(total);
                changed(
                    ClockEdit::SetTotalTicks(next),
                    "commands.time.set.time_marker",
                    id,
                    wrapped(next),
                )
            }
            Change::Add(ticks) => {
                let edit = ClockEdit::AddTicks(ticks);
                let mut next = self.state;
                next.apply(edit);
                let next = next.total_ticks;
                changed(
                    edit,
                    "commands.time.set.absolute",
                    Some(next.into()),
                    wrapped(next),
                )
            }
            Change::Pause if self.state.paused => {
                return refused("commands.time.pause.already_paused", None);
            }
            Change::Pause => changed(ClockEdit::SetPaused(true), "commands.time.pause", None, 1),
            Change::Resume if !self.state.paused => {
                return refused("commands.time.pause.already_running", None);
            }
            Change::Resume => changed(ClockEdit::SetPaused(false), "commands.time.resume", None, 1),
            Change::Rate(rate) if self.state.rate == rate => {
                return refused("commands.time.rate.already_same", Some(rate.into()));
            }
            Change::Rate(rate) => changed(
                ClockEdit::SetRate(rate),
                "commands.time.rate",
                Some(rate.into()),
                1,
            ),
        })
    }

    fn timeline(
        &self,
        name: ResourceLocation<'_>,
        key: &'static str,
        value: impl Fn(i64, Option<i64>) -> i64,
    ) -> Result<(Text, i64), CommandFailure> {
        let registries = self.context.lookup().registry_lookup();
        let (name, timeline) = registries
            .timeline(name)
            .ok_or_else(CommandFailure::failed)?;
        let name = name.to_string().into();
        if timeline.clock != self.id {
            return Err(CommandFailure::translate(
                "commands.time.wrong_timeline_for_clock",
                vec![name, self.name()],
            ));
        }
        let period = timeline.period_ticks.map(i64::from);
        let value = value(self.state.total_ticks, period);
        Ok((Text::translate_args(key, vec![name, value.into()]), value))
    }
}

fn select_clock<'c, 'w, 's>(
    context: &'c VanillaContext<'w, 's>,
    clocks: &WorldClocks,
    name: Option<ResourceLocation<'_>>,
) -> Result<Clock<'c, 'w, 's>, CommandFailure> {
    let registries = context.lookup().registry_lookup();
    let id = if name.is_some() {
        registries.clock(name).ok_or_else(CommandFailure::failed)?
    } else {
        let DimensionClock {
            dimension_type,
            clock,
        } = registries
            .dimension_clock()
            .ok_or_else(CommandFailure::failed)?;
        clock.ok_or_else(|| {
            let dimension_type = dimension_type.map(ToString::to_string);
            CommandFailure::translate(
                "commands.time.no_default_clock",
                vec![dimension_type.unwrap_or_default().into()],
            )
        })?
    };
    let state = *clocks.get(id).ok_or_else(CommandFailure::failed)?;
    Ok(Clock { context, id, state })
}

fn change_clock(
    call: Call<ClockChange>,
    context: VanillaContext,
    clocks: Res<WorldClocks>,
    mut output: CommandOutput,
    mut edits: ResMut<EffectQueue<EditClock>>,
) -> CommandResult {
    let ClockChange { clock, change } = call.input;
    let clock = select_clock(&context, &clocks, clock)?;
    let Changed {
        edit,
        message,
        result,
    } = clock.change(change)?;
    let clock = clock.id;
    output.effect(&mut edits, EditClock { clock, edit });
    output.success(call.invocation, message, Feedback::SourceAndOperators);
    Ok(result)
}

fn query_clock(
    call: Call<ClockQuery>,
    context: VanillaContext,
    clocks: Res<WorldClocks>,
    mut output: CommandOutput,
) -> CommandResult {
    let ClockQuery { clock, query } = call.input;
    let clock = select_clock(&context, &clocks, clock)?;
    let (message, value) = match query {
        Queried::Time => {
            let total = clock.state.total_ticks;
            let args = vec![clock.name(), total.into()];
            let message = Text::translate_args("commands.time.query.absolute", args);
            (message, total)
        }
        Queried::Timeline(name) => {
            clock.timeline(name, "commands.time.query.timeline", |total, period| {
                period.and_then(|p| total.checked_rem(p)).unwrap_or(total)
            })?
        }
        Queried::Repetition(name) => clock.timeline(
            name,
            "commands.time.query.timeline.repetitions",
            |total, period| period.and_then(|p| total.checked_div(p)).unwrap_or(0),
        )?,
    };
    output.success(call.invocation, message, Feedback::Source);
    Ok(wrapped(value))
}

fn game_time(call: Call, time: Res<GameTime>, mut output: CommandOutput) -> CommandResult {
    let time = time.0;
    output.success(
        call.invocation,
        Text::translate_args("commands.time.query.gametime", vec![time.into()]),
        Feedback::Source,
    );
    Ok(wrapped(time))
}

#[cfg(test)]
mod tests {
    use super::wrapped;

    #[test]
    fn a_result_wraps_at_two_to_the_31_minus_one() {
        for (value, result) in [
            (2_147_483_646, 2_147_483_646),
            (2_147_483_647, 0),
            (2_147_483_648, 1),
        ] {
            assert_eq!(wrapped(value), result, "{value}");
        }
    }
}
