use bevy_ecs::prelude::*;
use mcrs_command_graph::{ArgumentHandle, BuildError, NodeId};
use mcrs_command_reader::FloatArgument;
use mcrs_minecraft_command::{CommandLevel, PermissionCheck};
use mcrs_minecraft_command_argument::TimeArgument;
use mcrs_minecraft_command_argument_vanilla::SuggestedArgument;
use mcrs_minecraft_command_context::{CommandFailure, CommandResult};
use mcrs_minecraft_command_effects::{
    Call, CommandOutput, CommandRegistrar, EffectQueue, Feedback,
};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, system_message};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_shared::ServerEdit;
use mcrs_minecraft_engine_tick::{
    PaceEdit, SprintReport, TICK_SAMPLES, TickPace, TickState, TickTiming,
};
use mcrs_minecraft_text::{IntoText, Text, TranslateArg};
use mcrs_minecraft_vanilla_command_set::{VanillaCommands, VanillaContext};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Branch {
    Query,
    Change(ChangeBranch),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChangeBranch {
    Rate,
    Freeze,
    Unfreeze,
    Step,
    StepStop,
    Sprint,
    SprintStop,
}

#[derive(Clone, Copy)]
pub(crate) struct TickCommand {
    rate: ArgumentHandle<SuggestedArgument<FloatArgument>>,
    step: ArgumentHandle<SuggestedArgument<TimeArgument>>,
    sprint: ArgumentHandle<SuggestedArgument<TimeArgument>>,
}

pub(crate) fn build(
    registrar: &mut CommandRegistrar<'_, VanillaCommands, Branch>,
) -> Result<TickCommand, BuildError> {
    let tick = registrar
        .literal(NodeId::ROOT, "tick")
        .requires(PermissionCheck::Require(CommandLevel::Admins))
        .id()?;
    let _ = registrar
        .literal(tick, "query")
        .runs(Branch::Query)
        .in_any_world()
        .id()?;
    let rate = registrar.literal(tick, "rate").id()?;
    let rate = registrar
        .arg(
            rate,
            "rate",
            SuggestedArgument {
                argument: FloatArgument {
                    min: 1.0,
                    max: 10000.0,
                },
                strings: &["20"],
            },
        )
        .runs(Branch::Change(ChangeBranch::Rate))
        .in_any_world()
        .id()?;
    let step = registrar
        .literal(tick, "step")
        .runs(Branch::Change(ChangeBranch::Step))
        .in_any_world()
        .id()?;
    let _ = registrar
        .literal(step, "stop")
        .runs(Branch::Change(ChangeBranch::StepStop))
        .in_any_world()
        .id()?;
    let step = registrar
        .arg(
            step,
            "time",
            SuggestedArgument {
                argument: TimeArgument {
                    min: 1,
                    max: i32::MAX,
                },
                strings: &["1t", "1s"],
            },
        )
        .runs(Branch::Change(ChangeBranch::Step))
        .in_any_world()
        .id()?;
    let sprint = registrar.literal(tick, "sprint").id()?;
    let _ = registrar
        .literal(sprint, "stop")
        .runs(Branch::Change(ChangeBranch::SprintStop))
        .in_any_world()
        .id()?;
    let sprint = registrar
        .arg(
            sprint,
            "time",
            SuggestedArgument {
                argument: TimeArgument {
                    min: 1,
                    max: i32::MAX,
                },
                strings: &["60s", "1d", "3d"],
            },
        )
        .runs(Branch::Change(ChangeBranch::Sprint))
        .in_any_world()
        .id()?;
    let _ = registrar
        .literal(tick, "unfreeze")
        .runs(Branch::Change(ChangeBranch::Unfreeze))
        .in_any_world()
        .id()?;
    let _ = registrar
        .literal(tick, "freeze")
        .runs(Branch::Change(ChangeBranch::Freeze))
        .in_any_world()
        .id()?;
    Ok(TickCommand { rate, step, sprint })
}

fn millis_text(nanos: u64) -> String {
    format!("{:.1}", nanos as f32 / 1.0e6)
}

fn rate_text(rate: f32) -> String {
    format!("{rate:.1}")
}

pub(crate) fn query_messages(pace: TickState, timing: TickTiming) -> [Text; 3] {
    let average = timing.average_nanos;
    let status = if pace.is_sprinting() {
        "commands.tick.status.sprinting"
    } else if pace.is_frozen() {
        "commands.tick.status.frozen"
    } else if pace.target_nanos() < average {
        "commands.tick.status.lagging"
    } else {
        "commands.tick.status.running"
    };
    let rate = if pace.is_sprinting() {
        Text::translate(
            "commands.tick.query.rate.sprinting",
            vec![
                rate_text(pace.rate()).into_text(),
                millis_text(average).into_text(),
            ],
        )
    } else {
        Text::translate(
            "commands.tick.query.rate.running",
            vec![
                rate_text(pace.rate()).into_text(),
                millis_text(average).into_text(),
                millis_text(pace.target_nanos()).into_text(),
            ],
        )
    };
    let percentiles = Text::translate_args(
        "commands.tick.query.percentiles",
        vec![
            TranslateArg::Text(millis_text(timing.median_nanos).into_text()),
            TranslateArg::Text(millis_text(timing.p95_nanos).into_text()),
            TranslateArg::Text(millis_text(timing.p99_nanos).into_text()),
            i32::try_from(TICK_SAMPLES).unwrap_or(i32::MAX).into(),
        ],
    );
    [Text::translate(status, vec![]), rate, percentiles]
}

fn report_message(report: SprintReport, pace: TickState) -> Text {
    let target_millis = pace.target_nanos() as f64 / 1.0e6;
    Text::translate_args(
        "commands.tick.sprint.report",
        vec![
            report.ticks_per_second().into(),
            TranslateArg::Text(format!("{:.2}", report.millis_per_tick(target_millis)).into_text()),
        ],
    )
}

struct Change {
    edit: ServerEdit,
    message: Text,
    result: i32,
}

impl Change {
    fn new(edit: ServerEdit, key: &'static str, result: i32) -> Self {
        Self {
            edit,
            message: Text::translate(key, vec![]),
            result,
        }
    }
}

fn change(
    call: &Call<Branch, TickCommand>,
    branch: ChangeBranch,
    context: &VanillaContext,
    pace: TickState,
) -> Result<Change, CommandFailure> {
    let fail = |key: &'static str| Err(CommandFailure::translate(key, vec![]));
    let step = |ticks: i32| Change {
        edit: ServerEdit::Pace(PaceEdit::Step {
            ticks: u64::try_from(ticks).unwrap_or_default(),
        }),
        message: Text::translate_args("commands.tick.step.success", vec![ticks.into()]),
        result: 1,
    };
    match branch {
        ChangeBranch::Rate => {
            let rate = context.arg(&call.invocation, call.command.rate)?;
            Ok(Change {
                edit: ServerEdit::Pace(PaceEdit::TickRate { rate }),
                message: Text::translate(
                    "commands.tick.rate.success",
                    vec![rate_text(rate).into_text()],
                ),
                result: rate as i32,
            })
        }
        ChangeBranch::Freeze => Ok(Change::new(
            ServerEdit::Pace(PaceEdit::Freeze),
            "commands.tick.status.frozen",
            1,
        )),
        ChangeBranch::Unfreeze => Ok(Change::new(
            ServerEdit::Pace(PaceEdit::Unfreeze),
            "commands.tick.status.running",
            0,
        )),
        ChangeBranch::Step if !pace.is_frozen() => fail("commands.tick.step.fail"),
        ChangeBranch::Step => Ok(step(
            context
                .opt(&call.invocation, call.command.step)?
                .unwrap_or(1),
        )),
        ChangeBranch::StepStop if pace.steps() == 0 => fail("commands.tick.step.stop.fail"),
        ChangeBranch::StepStop => Ok(Change::new(
            ServerEdit::Pace(PaceEdit::StopStep),
            "commands.tick.step.stop.success",
            1,
        )),
        ChangeBranch::Sprint => {
            let ticks = context.arg(&call.invocation, call.command.sprint)?;
            Ok(Change::new(
                ServerEdit::Pace(PaceEdit::StartSprint {
                    ticks: u64::try_from(ticks).unwrap_or_default(),
                }),
                "commands.tick.status.sprinting",
                1,
            ))
        }
        ChangeBranch::SprintStop if !pace.is_sprinting() => fail("commands.tick.sprint.stop.fail"),
        ChangeBranch::SprintStop => Ok(Change::new(
            ServerEdit::Pace(PaceEdit::StopSprint),
            "commands.tick.sprint.stop.success",
            1,
        )),
    }
}

pub(crate) fn run(
    In(call): In<Call<Branch, TickCommand>>,
    context: VanillaContext,
    tick_state: Option<Res<TickState>>,
    timing: Option<Res<TickTiming>>,
    mut output: CommandOutput,
    mut changes: ResMut<EffectQueue<ServerEdit>>,
) -> CommandResult {
    let Some(pace) = tick_state.as_deref().copied() else {
        return Err(CommandFailure::failed());
    };
    let Branch::Change(branch) = call.branch else {
        let timing = timing.as_deref().copied().unwrap_or_default();
        for message in query_messages(pace, timing) {
            output.success(&call.invocation, message, Feedback::Source);
        }
        return Ok(pace.rate() as i32);
    };
    let change = change(&call, branch, &context, pace)?;
    if branch == ChangeBranch::Sprint && pace.is_sprinting() {
        output.success(
            &call.invocation,
            Text::translate("commands.tick.sprint.stop.success", vec![]),
            Feedback::SourceAndOperators,
        );
    }
    output.effect(&mut changes, change.edit);
    output.success(
        &call.invocation,
        change.message,
        Feedback::SourceAndOperators,
    );
    Ok(change.result)
}

#[cfg_attr(mcrs_lint, mcrs::event_condition)]
pub(crate) fn sprint_reported(pace: Option<Res<TickPace>>) -> bool {
    pace.is_some_and(|pace| pace.has_report())
}

pub(crate) fn report_sprint(
    mut pace: ResMut<TickPace>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    let Some(report) = pace.take_report() else {
        return;
    };
    let message = report_message(report, pace.state());
    packets.write_batch(system_message(PlayerSession::SERVER, &message));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(values: &[&str]) -> Vec<mcrs_minecraft_text::TranslateArg> {
        values
            .iter()
            .map(|value| TranslateArg::Text(value.to_string().into_text()))
            .collect()
    }

    #[test]
    fn the_query_reports_the_state_the_rate_and_the_sorted_percentiles() {
        let mut pace = TickPace::new(20);
        for millis in (1..=100).rev() {
            pace.begin_tick();
            pace.end_tick(millis * 1_000_000);
        }
        let [status, rate, percentiles] = query_messages(pace.state(), pace.timing());
        assert_eq!(
            status,
            Text::translate("commands.tick.status.lagging", vec![])
        );
        assert_eq!(
            rate,
            Text::translate_args(
                "commands.tick.query.rate.running",
                texts(&["20.0", "50.5", "50.0"])
            )
        );
        let mut expected = texts(&["51.0", "96.0", "100.0"]);
        expected.push(100.into());
        assert_eq!(
            percentiles,
            Text::translate_args("commands.tick.query.percentiles", expected)
        );
    }

    #[test]
    fn the_report_truncates_the_ticks_per_second_and_rounds_the_milliseconds() {
        let pace = TickPace::new(20).state();
        let report = SprintReport {
            ticks: 200,
            nanos: 1_234_567_890,
        };
        let mut expected = vec![162.into()];
        expected.extend(texts(&["6.17"]));
        assert_eq!(
            report_message(report, pace),
            Text::translate_args("commands.tick.sprint.report", expected)
        );
    }
}
