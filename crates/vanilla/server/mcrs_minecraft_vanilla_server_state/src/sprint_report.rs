use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, system_message};
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_tick::{SprintReport, TickPace, TickState};
use mcrs_minecraft_text::{IntoText, Text, TranslateArg};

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

    #[test]
    fn the_report_truncates_the_ticks_per_second_and_rounds_the_milliseconds() {
        let pace = TickPace::new(20).state();
        let report = SprintReport {
            ticks: 200,
            nanos: 1_234_567_890,
        };
        let expected = vec![162.into(), TranslateArg::Text("6.17".into_text())];
        assert_eq!(
            report_message(report, pace),
            Text::translate_args("commands.tick.sprint.report", expected)
        );
    }
}
