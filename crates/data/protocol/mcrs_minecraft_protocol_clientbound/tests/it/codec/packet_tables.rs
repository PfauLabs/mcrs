use std::collections::BTreeMap;

use mcrs_minecraft_protocol::table::{Decoded, TABLES, Table};
use mcrs_minecraft_protocol::{BodyError, ConnectionState, PacketSide};
use mcrs_minecraft_protocol_clientbound::packet_ids as clientbound_ids;
use mcrs_minecraft_protocol_clientbound::table::game_clientbound;
use mcrs_minecraft_protocol_serverbound::packet_ids as serverbound_ids;
use mcrs_minecraft_protocol_serverbound::table::game_serverbound;
use serde::Deserialize;

#[derive(Deserialize)]
struct Row {
    protocol_id: i32,
}

type Report = BTreeMap<String, BTreeMap<String, BTreeMap<String, Row>>>;

fn report() -> Report {
    serde_json::from_str(include_str!(
        "../../../../../../../assets/mcrs/reports/packets.json"
    ))
    .unwrap()
}

fn state_key(state: ConnectionState) -> &'static str {
    match state {
        ConnectionState::Handshaking => "handshake",
        ConnectionState::Status => "status",
        ConnectionState::Login => "login",
        ConnectionState::Configuration => "configuration",
        ConnectionState::Game => "play",
    }
}

fn side_key(side: PacketSide) -> &'static str {
    match side {
        PacketSide::Clientbound => "clientbound",
        PacketSide::Serverbound => "serverbound",
    }
}

#[test]
fn the_generated_native_names_are_the_names_of_the_native_tables() {
    for table in TABLES {
        let key = format!("{}/{}", state_key(table.state), side_key(table.side));
        let generated = match table.side {
            PacketSide::Clientbound => clientbound_ids::PACKET_NAMES_778,
            PacketSide::Serverbound => serverbound_ids::PACKET_NAMES_778,
        };
        let names = generated
            .iter()
            .find(|names| names.state == table.state && names.side == table.side)
            .unwrap();
        assert_eq!(names.names, table.names, "{key}");
    }
}

#[test]
fn the_tables_are_the_reports_tables_in_names_and_order() {
    let report = report();
    let from_report: Vec<(&str, &str)> = report
        .iter()
        .flat_map(|(state, sides)| {
            sides
                .keys()
                .map(move |side| (state.as_str(), side.as_str()))
        })
        .collect();
    let mut from_tables: Vec<(&str, &str)> = TABLES
        .iter()
        .map(|table| (state_key(table.state), side_key(table.side)))
        .collect();
    from_tables.sort_unstable();
    assert_eq!(from_tables, from_report);

    for table in TABLES {
        let rows = &report[state_key(table.state)][side_key(table.side)];
        let mut by_id: Vec<(i32, &str)> = rows
            .iter()
            .map(|(name, row)| (row.protocol_id, name.strip_prefix("minecraft:").unwrap()))
            .collect();
        by_id.sort_unstable();
        let ids: Vec<i32> = by_id.iter().map(|(id, _)| *id).collect();
        assert_eq!(
            ids,
            (0..by_id.len() as i32).collect::<Vec<_>>(),
            "{} ids in the report",
            table.name
        );
        let names: Vec<&str> = by_id.iter().map(|(_, name)| *name).collect();
        assert_eq!(names, table.names, "{}", table.name);
    }
}

#[derive(Debug)]
enum Outcome {
    Packet,
    NotImplemented { name: &'static str, left: usize },
    Unknown(i32),
    Failed(String),
}

fn outcome<P>(result: Result<Decoded<P>, BodyError>, left: usize) -> Outcome {
    match result {
        Ok(Decoded::Packet(_)) => Outcome::Packet,
        Ok(Decoded::NotImplemented(name)) => Outcome::NotImplemented { name, left },
        Ok(Decoded::Unknown(id)) => Outcome::Unknown(id),
        Err(error) => Outcome::Failed(format!("{error:#}")),
    }
}

macro_rules! decode_in {
    (game_clientbound, $id:expr, $r:expr) => {
        game_clientbound::decode($id, $r)
    };
    (game_serverbound, $id:expr, $r:expr) => {
        game_serverbound::decode($id, $r)
    };
    ($table:ident, $id:expr, $r:expr) => {
        mcrs_minecraft_protocol::table::$table::decode($id, $r)
    };
}

macro_rules! decode_each_id {
    ($($table:ident: $enum:ident $(<$tlt:lifetime>)?, $state:ident, $side:ident in ($($module:tt)*) {
        $($name:literal $(=> $ty:ident $(<$lt:lifetime>)? $([$charge:ident])?)?,)*
    })*) => {
        fn decode_each_id(body: &[u8]) -> Vec<(&'static str, i32, Outcome)> {
            let mut outcomes = Vec::new();
            $(
                for id in -1..=mcrs_minecraft_protocol::table::$table::NAMES.len() as i32 {
                    let mut r = body;
                    let result = decode_in!($table, id, &mut r);
                    outcomes.push((stringify!($table), id, outcome(result, r.len())));
                }
            )*
            outcomes
        }
    };
}

mcrs_minecraft_protocol::for_each_packet_table!(decode_each_id);

fn table_named(name: &str) -> &'static Table {
    match name {
        "game_clientbound" => &game_clientbound::TABLE,
        "game_serverbound" => &game_serverbound::TABLE,
        _ => TABLES.iter().find(|table| table.name == name).unwrap(),
    }
}

#[test]
fn every_row_of_every_table_has_an_outcome() {
    let body = [0u8; 3];
    for (table, id, outcome) in decode_each_id(&body) {
        let names = table_named(table).names;
        let typed = table_named(table).typed;
        let in_table = usize::try_from(id).ok().filter(|row| *row < names.len());
        match (in_table, &outcome) {
            (None, Outcome::Unknown(unknown)) => assert_eq!(*unknown, id, "{table}"),
            (None, other) => panic!("{table} id {id} is outside the table but is {other:?}"),
            (Some(row), Outcome::NotImplemented { name, left }) => {
                assert_eq!(*name, names[row], "{table}");
                assert!(!typed.contains(name), "{table} {name} has a structure");
                assert_eq!(*left, 0, "{table} {name} leaves its body");
            }
            (Some(row), Outcome::Packet) => {
                assert!(typed.contains(&names[row]), "{table} {}", names[row]);
            }
            (Some(row), Outcome::Failed(error)) => {
                assert!(typed.contains(&names[row]), "{table} {}", names[row]);
                assert!(error.contains(names[row]), "{table}: {error}");
            }
            (Some(_), Outcome::Unknown(_)) => panic!("{table} id {id} is a row but is unknown"),
        }
    }
}

#[test]
fn no_body_makes_a_decode_panic() {
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut bodies: Vec<Vec<u8>> = vec![vec![0xff; 64], vec![0x00; 64], vec![0x7f; 64]];
    for length in 0..40usize {
        for _ in 0..16 {
            bodies.push((0..length).map(|_| next() as u8).collect());
        }
    }
    for body in &bodies {
        decode_each_id(body);
    }
}
