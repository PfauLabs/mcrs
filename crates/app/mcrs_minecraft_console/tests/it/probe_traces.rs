use crate::embedded_server::EmbeddedServer;
use mcrs_minecraft_engine_access::BanList;
use mcrs_minecraft_probe_trace::{KnownDifferences, Scenario, Trace, differences};
use std::fs;
use std::path::Path;

const PROBE: &str = "../../../tools/mcrs_minecraft_probe";

#[derive(Clone, Copy, PartialEq)]
enum ChatPart {
    PlainMessages,
    MessagesAndActions,
    Removals,
}

fn runs_in(part: ChatPart, step: &str) -> bool {
    if step == "prepare" || step.starts_with("join-") {
        return true;
    }
    let of_step = if step.starts_with("msg-plain") {
        ChatPart::PlainMessages
    } else if step.starts_with("msg-") || step.starts_with("me-") {
        ChatPart::MessagesAndActions
    } else {
        ChatPart::Removals
    };
    of_step == part
}

#[test]
fn bans_match_the_vanilla_trace() {
    matches_the_vanilla_trace("bans", "bans", |_| true);
}

#[test]
fn kick_parse_errors_match_the_vanilla_trace() {
    matches_the_vanilla_trace("kick-parse", "kick_parse", |_| true);
}

#[test]
fn private_messages_of_a_plain_player_match_the_vanilla_trace() {
    matches_the_vanilla_trace("msg-plain", "chat_commands", |step| {
        runs_in(ChatPart::PlainMessages, step)
    });
}

#[test]
fn operator_messages_and_actions_match_the_vanilla_trace() {
    matches_the_vanilla_trace("msg-and-me", "chat_commands", |step| {
        runs_in(ChatPart::MessagesAndActions, step)
    });
}

#[test]
fn kick_and_the_remaining_chat_steps_match_the_vanilla_trace() {
    matches_the_vanilla_trace("removals", "chat_commands", |step| {
        runs_in(ChatPart::Removals, step)
    });
}

fn matches_the_vanilla_trace(case: &str, name: &str, runs: impl Fn(&str) -> bool) {
    let probe = Path::new(PROBE);
    let mut scenario: Scenario =
        serde_json::from_slice(&fs::read(probe.join(format!("scenarios/{name}.json"))).unwrap())
            .unwrap();
    let mut vanilla: Trace =
        serde_json::from_slice(&fs::read(probe.join(format!("traces/{name}.json"))).unwrap())
            .unwrap();
    let mut known: KnownDifferences =
        serde_json::from_slice(&fs::read(probe.join(format!("traces/{name}.mcrs.json"))).unwrap())
            .unwrap();
    scenario.steps.retain(|step| runs(&step.id));
    vanilla.steps.retain(|step| runs(&step.id));
    known
        .differences
        .retain(|difference| runs(&difference.step.id));
    known.skipped.retain(|skipped| runs(&skipped.id));
    let run = known.mcrs_scenario(&scenario);

    let directory = std::env::temp_dir().join(format!("mcrs-probe-{case}-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    let ban_file = directory.join("banned-players.json");
    fs::write(
        &ban_file,
        serde_json::to_vec(&scenario.target.banned_players).unwrap(),
    )
    .unwrap();

    let server = EmbeddedServer::start(&scenario.target, BanList::read(&ban_file));
    let mcrs = server.run(&run, Some(ban_file));
    server.stop();
    fs::remove_dir_all(&directory).ok();

    let differences = differences(&vanilla, &known, &mcrs.unwrap()).unwrap();
    assert!(
        differences.is_empty(),
        "{case}: the embedded server differs from the vanilla trace and the known differences:\n{differences}"
    );
}
