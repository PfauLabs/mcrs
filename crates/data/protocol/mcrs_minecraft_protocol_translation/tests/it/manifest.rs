use mcrs_minecraft_fixtures::workspace_root;
use std::collections::BTreeSet;
use std::sync::LazyLock;

use mcrs_minecraft_protocol::EndpointProfile;
use mcrs_minecraft_protocol_translation_core::Schema;
use serde::Deserialize;

use crate::packet_names;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Hop {
    #[serde(skip)]
    file: String,
    older: i32,
    newer: i32,
    packets: Vec<Row>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    state: State,
    direction: Direction,
    packet: Option<String>,
    older: Option<String>,
    class: Class,
    scope: Option<Scope>,
    outcome: Outcome,
    carries: Vec<String>,
    profiles: Vec<String>,
    status: Status,
    rule: String,
    rule_revision: u32,
    limitation: Option<String>,
    tests: Vec<String>,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
enum State {
    Handshake,
    Status,
    Login,
    Configuration,
    Play,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "kebab-case")]
enum Direction {
    ClientboundDown,
    ServerboundUp,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
enum Class {
    Identity,
    Renumber,
    Structural,
    Stateful,
    Synthesis,
    Emulation,
    Degrade,
    Unsupported,
    Unclassified,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
enum Scope {
    Cohort,
    Session,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
enum Outcome {
    None,
    Degrade,
    Emulate,
    Resync,
    Disconnect,
}

const CARRIES: [&str; 17] = [
    "item-stack",
    "text",
    "entity-metadata",
    "chunk-section",
    "block-state",
    "particle",
    "sound",
    "entity-type",
    "synced-id",
    "block",
    "item",
    "menu",
    "mob-effect",
    "fluid",
    "command-argument-type",
    "data-component-type",
    "point-of-interest-type",
];

const PROFILES: [&str; 2] = ["lobby", "general"];

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
enum Status {
    #[serde(rename = "specified")]
    Specified,
    #[serde(rename = "implemented")]
    Implemented,
    #[serde(rename = "tested")]
    Tested,
    #[serde(rename = "n/a")]
    NotApplicable,
}

const PROTOCOL_CONTROL: [&str; 7] = [
    "minecraft:intention",
    "minecraft:login_finished",
    "minecraft:login_acknowledged",
    "minecraft:finish_configuration",
    "minecraft:start_configuration",
    "minecraft:configuration_acknowledged",
    "minecraft:keep_alive",
];

static HOPS: LazyLock<Vec<Hop>> = LazyLock::new(|| {
    let directory = format!(
        "{}/assets/mcrs/protocol_translation/manifest/hops",
        workspace_root().display()
    );
    let mut hops: Vec<Hop> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .map(|path| {
            let mut hop: Hop = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            hop.file = path.file_stem().unwrap().to_string_lossy().into_owned();
            hop
        })
        .collect();
    hops.sort_by_key(|hop| hop.older);
    hops
});

impl Row {
    fn key(&self) -> String {
        format!(
            "{:?} {:?} {:?}/{:?}",
            self.state, self.direction, self.packet, self.older
        )
    }

    fn names(&self) -> impl Iterator<Item = &str> {
        self.packet.iter().chain(&self.older).map(String::as_str)
    }
}

fn table(state: State, direction: Direction) -> String {
    let state = match state {
        State::Handshake => "handshake",
        State::Status => "status",
        State::Login => "login",
        State::Configuration => "configuration",
        State::Play => "play",
    };
    let side = match direction {
        Direction::ClientboundDown => "clientbound",
        Direction::ServerboundUp => "serverbound",
    };
    format!("{state}/{side}")
}

fn names(protocol: i32, table: &str) -> &'static [String] {
    packet_names::of(Schema::of(protocol).unwrap())
        .get(table)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

fn violations(check: impl Fn(&Row) -> bool) -> Vec<String> {
    HOPS.iter()
        .flat_map(|hop| {
            hop.packets
                .iter()
                .filter(|row| !check(row))
                .map(|row| format!("{}: {}", hop.file, row.key()))
        })
        .collect()
}

#[test]
fn every_packet_name_of_both_schemas_has_one_row_in_its_state_and_direction() {
    let mut missing = Vec::new();
    for hop in HOPS.iter() {
        assert_eq!(
            format!("{}-{}", hop.older, hop.newer),
            hop.file,
            "the file holds the hop of its name"
        );
        let states = [
            State::Handshake,
            State::Status,
            State::Login,
            State::Configuration,
            State::Play,
        ];
        for state in states {
            for direction in [Direction::ClientboundDown, Direction::ServerboundUp] {
                let key = table(state, direction);
                let rows: Vec<&Row> = hop
                    .packets
                    .iter()
                    .filter(|row| row.state == state && row.direction == direction)
                    .collect();
                let mut newer: Vec<&str> = rows
                    .iter()
                    .filter_map(|row| row.packet.as_deref())
                    .collect();
                let mut older: Vec<&str> =
                    rows.iter().filter_map(|row| row.older.as_deref()).collect();
                let mut expected_newer: Vec<&str> =
                    names(hop.newer, &key).iter().map(String::as_str).collect();
                let mut expected_older: Vec<&str> =
                    names(hop.older, &key).iter().map(String::as_str).collect();
                for list in [
                    &mut newer,
                    &mut older,
                    &mut expected_newer,
                    &mut expected_older,
                ] {
                    list.sort_unstable();
                }
                if newer != expected_newer || older != expected_older {
                    missing.push(format!("{}: {key}", hop.file));
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "tables without one row per name: {missing:?}"
    );
    let empty = violations(|row| row.names().next().is_some());
    assert!(empty.is_empty(), "rows without a name: {empty:?}");
}

#[test]
fn no_row_is_unclassified_and_no_outbound_row_is_unsupported() {
    let wrong = violations(|row| {
        row.class != Class::Unclassified
            && !(row.class == Class::Unsupported && row.direction == Direction::ClientboundDown)
    });
    assert!(
        wrong.is_empty(),
        "an unclassified row or an outbound unsupported row has no rule: {wrong:?}"
    );
}

#[test]
fn the_outcome_of_each_row_follows_its_class_and_direction() {
    let wrong = violations(|row| {
        let outbound = row.direction == Direction::ClientboundDown;
        match row.class {
            Class::Identity
            | Class::Renumber
            | Class::Structural
            | Class::Stateful
            | Class::Synthesis => row.outcome == Outcome::None,
            Class::Emulation => outbound && row.outcome == Outcome::Emulate,
            Class::Degrade => {
                row.outcome == Outcome::Degrade || (!outbound && row.outcome == Outcome::Resync)
            }
            Class::Unsupported => {
                !outbound && matches!(row.outcome, Outcome::Resync | Outcome::Disconnect)
            }
            Class::Unclassified => false,
        }
    });
    assert!(
        wrong.is_empty(),
        "the outcome follows the class and the direction: {wrong:?}"
    );
}

#[test]
fn outbound_rows_have_a_scope_and_inbound_rows_have_none() {
    let wrong =
        violations(|row| row.scope.is_some() == (row.direction == Direction::ClientboundDown));
    assert!(
        wrong.is_empty(),
        "a stage needs the scope of an outbound row, and an inbound row runs in the reader: {wrong:?}"
    );
}

#[test]
fn degrade_and_emulation_rows_state_a_limitation() {
    let wrong = violations(|row| {
        !matches!(row.class, Class::Degrade | Class::Emulation)
            || row
                .limitation
                .as_deref()
                .is_some_and(|text| !text.trim().is_empty())
    });
    assert!(
        wrong.is_empty(),
        "the operator page lists the limitation of each degrade and emulation row: {wrong:?}"
    );
}

#[test]
fn state_transition_and_keep_alive_rows_are_identity_or_renumber() {
    let wrong = violations(|row| {
        !row.names().any(|name| PROTOCOL_CONTROL.contains(&name))
            || matches!(row.class, Class::Identity | Class::Renumber)
            || (row.packet.as_deref() == Some("minecraft:login_finished")
                && row.class == Class::Structural)
    });
    assert!(
        wrong.is_empty(),
        "a state transition or a keep-alive packet keeps its body on each hop, except a login_finished that changes its layout: {wrong:?}"
    );
}

#[test]
fn each_row_names_its_rule_and_an_implemented_row_names_a_test() {
    let wrong = violations(|row| {
        !row.rule.is_empty()
            && row.rule_revision >= 1
            && (!matches!(row.status, Status::Implemented | Status::Tested)
                || !row.tests.is_empty())
    });
    assert!(
        wrong.is_empty(),
        "a row names its rule, and an implemented row names the test that runs it: {wrong:?}"
    );
}

#[test]
fn the_values_of_carries_and_profiles_are_known() {
    let wrong = violations(|row| {
        !row.profiles.is_empty()
            && row
                .profiles
                .iter()
                .all(|profile| PROFILES.contains(&profile.as_str()))
            && row
                .carries
                .iter()
                .all(|carry| CARRIES.contains(&carry.as_str()))
    });
    assert!(
        wrong.is_empty(),
        "carries and profiles take only known values: {wrong:?}"
    );
}

#[test]
fn endpoint_profiles_state_the_switch_packet_ids_of_their_schema() {
    let protocols: BTreeSet<i32> = HOPS.iter().flat_map(|hop| [hop.older, hop.newer]).collect();
    for protocol in protocols {
        let profile = EndpointProfile::of(protocol).unwrap();
        let position = |table: &str, name: &str| {
            names(protocol, table)
                .iter()
                .position(|other| other == name)
                .map(|index| i32::try_from(index).unwrap())
        };
        assert_eq!(profile.protocol(), protocol);
        assert_eq!(
            Some(profile.finish_configuration()),
            position(
                "configuration/clientbound",
                "minecraft:finish_configuration"
            ),
            "finish_configuration of {protocol}"
        );
        assert_eq!(
            Some(profile.start_configuration()),
            position("play/clientbound", "minecraft:start_configuration"),
            "start_configuration of {protocol}"
        );
    }
}
