use mcrs_minecraft_probe::redact_decode_error;
use mcrs_minecraft_probe_trace::{
    KnownDifference, MenuEvent, MenuPacket, Observed, PacketKind, PacketObserved, ProbeHand,
    Scenario, StepTrace, SwingObserved, Trace,
};
use mcrs_minecraft_protocol_field::SwingAnimationKind;
use mcrs_minecraft_text::Text;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

#[test]
fn every_scenario_loads_with_unique_step_ids() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios");
    for entry in fs::read_dir(&directory).unwrap() {
        let path = entry.unwrap().path();
        let scenario: Scenario = serde_json::from_str(&fs::read_to_string(&path).unwrap())
            .unwrap_or_else(|error| panic!("{path:?} is not a scenario: {error}"));
        let mut ids = BTreeSet::new();
        for step in &scenario.steps {
            assert!(
                ids.insert(&step.id),
                "{path:?} repeats the step id {}",
                step.id
            );
        }
    }
}

#[test]
fn every_trace_loads_with_the_default_json_depth_limit() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("traces");
    for entry in fs::read_dir(&directory).unwrap() {
        let path = entry.unwrap().path();
        let text = fs::read_to_string(&path).unwrap();
        let loaded = if path.to_string_lossy().ends_with(".mcrs.json") {
            serde_json::from_str::<Vec<KnownDifference>>(&text).map(drop)
        } else {
            serde_json::from_str::<Trace>(&text).map(drop)
        };
        loaded.unwrap_or_else(|error| panic!("{path:?} does not load: {error}"));
    }
}

#[test]
fn sequence_validates_nested_inventory_and_sequence_rules() {
    let nested_close = r#"{
        "steps": [
            {
                "id": "seq",
                "sequence": {
                    "steps": [
                        { "close": { "client": "Alice" } }
                    ]
                }
            }
        ]
    }"#;
    let nested_close_res: Result<Scenario, _> = serde_json::from_str(nested_close);
    let err = nested_close_res.unwrap_err().to_string();
    assert!(err.contains("observe.inventory"), "{err}");

    let nested_close_with_inventory = r#"{
        "observe": { "inventory": true },
        "steps": [
            {
                "id": "seq",
                "sequence": {
                    "steps": [
                        { "close": { "client": "Alice" } }
                    ]
                }
            }
        ]
    }"#;
    let allowed: Result<Scenario, _> = serde_json::from_str(nested_close_with_inventory);
    assert!(allowed.is_ok());

    let nested_sequence = r#"{
        "steps": [
            {
                "id": "seq",
                "sequence": {
                    "steps": [
                        { "punch": { "client": "Alice" } },
                        { "sequence": { "steps": [{ "wait": { "ms": 10 } }] } }
                    ]
                }
            }
        ]
    }"#;
    let nested_seq_res: Result<Scenario, _> = serde_json::from_str(nested_sequence);
    assert!(nested_seq_res.is_err());
}

#[test]
fn operator_levels_validate_range_and_membership() {
    let valid = r#"{
        "target": {
            "operators": ["Alice", "Carl"],
            "operator_levels": { "Carl": 1 }
        },
        "steps": []
    }"#;
    let scenario: Scenario = serde_json::from_str(valid).unwrap();
    assert_eq!(scenario.target.operator_level("Alice"), 4);
    assert_eq!(scenario.target.operator_level("Carl"), 1);

    let out_of_range = r#"{
        "target": {
            "operators": ["Carl"],
            "operator_levels": { "Carl": 5 }
        },
        "steps": []
    }"#;
    let out_of_range_res: Result<Scenario, _> = serde_json::from_str(out_of_range);
    assert!(out_of_range_res.is_err());

    let unlisted = r#"{
        "target": {
            "operators": ["Alice"],
            "operator_levels": { "Carl": 2 }
        },
        "steps": []
    }"#;
    let unlisted_res: Result<Scenario, _> = serde_json::from_str(unlisted);
    assert!(unlisted_res.is_err());
}

#[test]
fn normalize_per_client_groups_in_declared_client_order_and_keeps_arrival_order() {
    let clients = ["Charlie".to_owned(), "Bob".to_owned()];
    let close = |client: &str, container| MenuEvent {
        client: client.to_owned(),
        packet: MenuPacket::ContainerClose { container },
    };
    let packet = |client: &str, packet| PacketObserved {
        client: client.to_owned(),
        packet,
    };
    let swing = |client: &str| SwingObserved {
        client: client.to_owned(),
        subject: "Alice".to_owned(),
        hand: ProbeHand::Main,
        animation: SwingAnimationKind::Stab,
        duration: 6,
    };
    let make_step = |inventory: Vec<MenuEvent>, packets: Vec<PacketObserved>, swings| {
        let mut step = StepTrace {
            id: "step".to_owned(),
            deviation: None,
            observed: Observed::Sent {
                disconnects: Vec::new(),
                console_output: Vec::new(),
            },
            player_bans: None,
            inventory: Some(inventory),
            sounds: None,
            command_trees: None,
            swings: Some(swings),
            swing_bytes: None,
            animates: None,
            packets: Some(packets),
            checkpoints: Vec::new(),
            player_file: None,
        };
        step.normalize_per_client(&clients);
        step
    };

    let run_a = make_step(
        vec![close("Bob", 1), close("Charlie", 2), close("Bob", 3)],
        vec![
            packet("Bob", PacketKind::Sound),
            packet("Charlie", PacketKind::SwingAnimation),
            packet("Bob", PacketKind::SwingAnimation),
            packet("Charlie", PacketKind::Sound),
        ],
        vec![swing("Bob"), swing("Charlie")],
    );
    let run_b = make_step(
        vec![close("Charlie", 2), close("Bob", 1), close("Bob", 3)],
        vec![
            packet("Charlie", PacketKind::SwingAnimation),
            packet("Charlie", PacketKind::Sound),
            packet("Bob", PacketKind::Sound),
            packet("Bob", PacketKind::SwingAnimation),
        ],
        vec![swing("Charlie"), swing("Bob")],
    );

    assert_eq!(run_a, run_b);
    assert_eq!(
        run_a.inventory.unwrap(),
        [close("Charlie", 2), close("Bob", 1), close("Bob", 3)]
    );
    assert_eq!(
        run_a.packets.unwrap(),
        [
            packet("Charlie", PacketKind::SwingAnimation),
            packet("Charlie", PacketKind::Sound),
            packet("Bob", PacketKind::Sound),
            packet("Bob", PacketKind::SwingAnimation),
        ]
    );
}

#[test]
fn a_decode_error_disconnect_names_no_class() {
    let cases = [
        (
            "Internal Exception: org.example.FrameError: org.example.io.ReadError: Packet play/serverbound/minecraft:punch (PunchFrame) was larger than I expected, found 1 bytes extra",
            "Internal Exception: <decode error>: Packet play/serverbound/minecraft:punch was larger than I expected, found 1 bytes extra",
        ),
        (
            "Internal Exception: org.example.FrameError: the frame is too long",
            "Internal Exception: <decode error>: the frame is too long",
        ),
        (
            "Internal Exception: Packet play/serverbound/minecraft:punch (PunchFrame) was larger",
            "Internal Exception: Packet play/serverbound/minecraft:punch (PunchFrame) was larger",
        ),
        ("Timed out: see the log.", "Timed out: see the log."),
    ];
    for (received, recorded) in cases {
        let reason = Text::translate("disconnect.genericReason", [Text::text(received)]);
        assert_eq!(
            redact_decode_error(reason),
            Text::translate("disconnect.genericReason", [Text::text(recorded)]),
            "{received}"
        );
    }
}

#[test]
fn sync_position_requires_world_acks() {
    let missing_acks = r#"{
        "steps": [
            { "id": "join", "join": "Alice" },
            { "id": "sync", "sync_position": "Alice" }
        ]
    }"#;
    let err = serde_json::from_str::<Scenario>(missing_acks)
        .unwrap_err()
        .to_string();
    assert!(err.contains("sync_position"), "{err}");

    let nested_missing = r#"{
        "steps": [
            {
                "id": "seq",
                "sequence": { "steps": [{ "sync_position": "Alice" }] }
            }
        ]
    }"#;
    let nested_err = serde_json::from_str::<Scenario>(nested_missing)
        .unwrap_err()
        .to_string();
    assert!(nested_err.contains("sync_position"), "{nested_err}");

    let nested_with_swing = r#"{
        "observe": { "swing": true },
        "steps": [
            {
                "id": "seq",
                "sequence": { "steps": [{ "sync_position": "Alice" }] }
            }
        ]
    }"#;
    assert!(serde_json::from_str::<Scenario>(nested_with_swing).is_ok());

    let with_swing = r#"{
        "observe": { "swing": true },
        "steps": [
            { "id": "join", "join": "Alice" },
            { "id": "sync", "sync_position": "Alice" }
        ]
    }"#;
    assert!(serde_json::from_str::<Scenario>(with_swing).is_ok());
}
