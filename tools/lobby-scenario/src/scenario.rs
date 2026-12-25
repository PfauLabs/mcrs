use std::num::{NonZeroU32, NonZeroUsize};
use std::path::PathBuf;

use anyhow::{Context, ensure};
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_protocol::{PROTOCOL_1_21_4, PROTOCOL_1_21_11, PROTOCOL_26_1};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Scenario {
    pub name: String,
    pub seed: u64,
    pub baseline_players: usize,
    pub burst: Burst,
    pub final_players: usize,
    pub seconds: PhaseSeconds,
    pub churn_percent_per_minute: f64,
    pub clients: Vec<ClientShare>,
    pub crowd: Crowd,
    pub link: LinkShape,
    pub server: ServerSetup,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Burst {
    Shaped {
        players: usize,
        seconds: f64,
        weights: Vec<f64>,
    },
    Batches {
        players: usize,
        seconds: f64,
        size: usize,
    },
    Recorded(Vec<Flow>),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClientShare {
    pub protocol: i32,
    pub weight: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flow {
    pub at_ms: u64,
    pub joins: usize,
    pub leaves: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PhaseSeconds {
    pub baseline: f64,
    pub drain_limit: f64,
    pub steady: f64,
    pub disconnect: f64,
    pub recovery: f64,
}

impl Default for PhaseSeconds {
    fn default() -> Self {
        Self {
            baseline: 20.0,
            drain_limit: 60.0,
            steady: 60.0,
            disconnect: 5.0,
            recovery: 60.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Crowd {
    pub view_distance: u8,
    pub spread_blocks: f64,
    pub wander_blocks: f64,
    pub moving_share: f64,
    pub looks_per_second: f64,
    pub jumps_per_minute: f64,
    pub swings_per_minute: f64,
    pub chats_per_minute: f64,
    pub observers: usize,
}

impl Default for Crowd {
    fn default() -> Self {
        Self {
            view_distance: 8,
            spread_blocks: 24.0,
            wander_blocks: 8.0,
            moving_share: 0.7,
            looks_per_second: 2.0,
            jumps_per_minute: 6.0,
            swings_per_minute: 6.0,
            chats_per_minute: 0.0,
            observers: 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LinkShape {
    pub round_trip_ms: f64,
    pub jitter_ms: f64,
    pub total_mbit: Option<f64>,
    pub client_mbit: Option<f64>,
    pub receive_buffer_bytes: u32,
}

impl Default for LinkShape {
    fn default() -> Self {
        Self {
            round_trip_ms: 0.0,
            jitter_ms: 0.0,
            total_mbit: None,
            client_mbit: None,
            receive_buffer_bytes: 64 * 1024,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ServerSetup {
    pub world: Option<PathBuf>,
    pub preset: String,
    pub world_seed: u64,
    pub simulation_distance: Option<u8>,
    pub compression_threshold: i32,
    pub visible_players: Option<usize>,
    pub visible_turn_seconds: Option<f64>,
    pub listed_players: Option<usize>,
    pub join_messages: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shown_limit: Option<NonZeroUsize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full_views_per_second: Option<NonZeroU32>,
    pub mob_ai: bool,
    pub compute_threads: Option<usize>,
    pub log: String,
}

impl Default for ServerSetup {
    fn default() -> Self {
        Self {
            world: None,
            preset: "flat".to_owned(),
            world_seed: 0,
            simulation_distance: None,
            compression_threshold: 256,
            visible_players: None,
            visible_turn_seconds: None,
            listed_players: None,
            join_messages: true,
            shown_limit: None,
            full_views_per_second: None,
            mob_ai: true,
            compute_threads: None,
            log: "error".to_owned(),
        }
    }
}

impl Default for Scenario {
    fn default() -> Self {
        Self {
            name: "restart".to_owned(),
            seed: 1,
            baseline_players: 64,
            burst: Burst::Shaped {
                players: 2090,
                seconds: 6.0,
                weights: vec![200.0, 290.0, 340.0, 420.0, 420.0, 420.0],
            },
            final_players: 77,
            seconds: PhaseSeconds::default(),
            churn_percent_per_minute: 0.0,
            clients: native_clients(),
            crowd: Crowd::default(),
            link: LinkShape {
                total_mbit: Some(900.0),
                ..LinkShape::default()
            },
            server: ServerSetup::default(),
        }
    }
}

fn native_clients() -> Vec<ClientShare> {
    vec![ClientShare {
        protocol: VERSION.protocol_version,
        weight: 1.0,
    }]
}

pub fn mixed_clients() -> Vec<ClientShare> {
    [
        (PROTOCOL_1_21_11, 55.0),
        (PROTOCOL_1_21_4, 33.0),
        (PROTOCOL_26_1, 12.0),
    ]
    .map(|(protocol, weight)| ClientShare { protocol, weight })
    .to_vec()
}

pub const PRESETS: [(&str, &str); 8] = [
    (
        "lobby",
        "60 players, 2500 joins in 5 s in batches of 150, mixed clients, 40 visible players",
    ),
    ("lobby-even", "the lobby preset with evenly spread joins"),
    (
        "restart",
        "64 players, 2090 joins in 6 s with a peak of 420/s, 900 Mbit/s, down to 77",
    ),
    ("burst-2300", "2300 joins in 5 s"),
    ("burst-5000", "5000 joins in 5 s"),
    ("spike-5000", "5000 joins in 1 s"),
    (
        "churn",
        "1000 joins in 10 s, then 10 minutes where 20% of the players a minute rejoin",
    ),
    (
        "smoke",
        "100 joins in 2 s and short phases, to check the tool",
    ),
];

impl Scenario {
    pub fn preset(name: &str) -> anyhow::Result<Self> {
        let burst = |players, seconds, weights: &[f64]| Burst::Shaped {
            players,
            seconds,
            weights: weights.to_vec(),
        };
        let base = Self {
            name: name.to_owned(),
            ..Self::default()
        };
        let ramp = [0.7, 1.0, 1.15, 1.15, 1.0];
        let lobby = |burst| Self {
            baseline_players: 60,
            burst,
            final_players: 0,
            seconds: PhaseSeconds {
                baseline: 10.0,
                steady: 30.0,
                disconnect: 0.0,
                recovery: 15.0,
                ..PhaseSeconds::default()
            },
            clients: mixed_clients(),
            crowd: Crowd {
                view_distance: 4,
                ..Crowd::default()
            },
            link: LinkShape::default(),
            server: ServerSetup {
                visible_players: Some(40),
                ..ServerSetup::default()
            },
            ..base.clone()
        };
        Ok(match name {
            "lobby" => lobby(Burst::Batches {
                players: 2500,
                seconds: 5.0,
                size: 150,
            }),
            "lobby-even" => lobby(burst(2500, 5.0, &[1.0])),
            "restart" => base,
            "burst-2300" => Self {
                burst: burst(2300, 5.0, &ramp),
                ..base
            },
            "burst-5000" => Self {
                burst: burst(5000, 5.0, &ramp),
                ..base
            },
            "spike-5000" => Self {
                burst: burst(5000, 1.0, &[1.0]),
                ..base
            },
            "churn" => Self {
                burst: burst(1000, 10.0, &[1.0]),
                churn_percent_per_minute: 20.0,
                seconds: PhaseSeconds {
                    steady: 600.0,
                    ..PhaseSeconds::default()
                },
                ..base
            },
            "smoke" => Self {
                baseline_players: 8,
                burst: burst(100, 2.0, &[1.0, 2.0]),
                final_players: 10,
                seconds: PhaseSeconds {
                    baseline: 3.0,
                    drain_limit: 20.0,
                    steady: 5.0,
                    disconnect: 1.0,
                    recovery: 5.0,
                },
                churn_percent_per_minute: 60.0,
                ..base
            },
            other => anyhow::bail!(
                "no preset {other}; the presets are {}",
                PRESETS.map(|(name, _)| name).join(", ")
            ),
        })
    }

    pub fn check(&self) -> anyhow::Result<()> {
        ensure!(self.baseline_players > 0, "a run needs a baseline player");
        ensure!(
            self.crowd.observers <= self.baseline_players,
            "the observers are baseline players, so there cannot be more of them"
        );
        ensure!(
            !self.clients.is_empty()
                && self
                    .clients
                    .iter()
                    .all(|share| share.weight.is_finite() && share.weight > 0.0),
            "a run needs a client version, each with a weight above 0"
        );
        ensure!(
            (0.0..=1.0).contains(&self.crowd.moving_share),
            "the moving share is from 0 to 1"
        );
        let rates = [
            self.churn_percent_per_minute,
            self.crowd.looks_per_second,
            self.crowd.jumps_per_minute,
            self.crowd.swings_per_minute,
            self.crowd.chats_per_minute,
            self.crowd.spread_blocks,
            self.crowd.wander_blocks,
            self.link.round_trip_ms,
            self.link.jitter_ms,
            self.seconds.baseline,
            self.seconds.drain_limit,
            self.seconds.steady,
            self.seconds.disconnect,
            self.seconds.recovery,
        ];
        ensure!(
            rates.iter().all(|rate| rate.is_finite() && *rate >= 0.0),
            "a rate, a distance or a time is a finite number that is not negative"
        );
        let speeds = [self.link.total_mbit, self.link.client_mbit];
        ensure!(
            speeds
                .into_iter()
                .flatten()
                .all(|speed| speed.is_finite() && speed > 0.0),
            "a link speed is above 0 Mbit/s"
        );
        self.burst.check()
    }

    pub fn most_players(&self) -> usize {
        self.baseline_players.saturating_add(self.burst.joins())
    }
}

impl Burst {
    fn check(&self) -> anyhow::Result<()> {
        match self {
            Self::Shaped {
                seconds, weights, ..
            } => {
                ensure!(
                    seconds.is_finite() && *seconds > 0.0,
                    "the burst takes more than 0 s"
                );
                ensure!(
                    weights
                        .iter()
                        .all(|weight| weight.is_finite() && *weight >= 0.0)
                        && weights.iter().sum::<f64>() > 0.0,
                    "the burst needs weights of 0 or more with a sum above 0"
                );
            }
            Self::Batches { seconds, size, .. } => ensure!(
                seconds.is_finite() && *seconds > 0.0 && *size > 0,
                "a batch has a player and the burst takes more than 0 s"
            ),
            Self::Recorded(flows) => {
                ensure!(!flows.is_empty(), "the recorded burst has no row");
                ensure!(
                    flows.is_sorted_by(|left, right| left.at_ms < right.at_ms),
                    "the times of a recorded burst rise from row to row"
                );
            }
        }
        Ok(())
    }

    pub(crate) fn joins(&self) -> usize {
        match self {
            Self::Shaped { players, .. } | Self::Batches { players, .. } => *players,
            Self::Recorded(flows) => flows.iter().map(|flow| flow.joins).sum(),
        }
    }
}

pub fn read_flows(text: &str) -> anyhow::Result<Vec<Flow>> {
    let mut flows = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("at_ms") {
            continue;
        }
        let place = || format!("line {} is not `at_ms,joins,leaves`", number + 1);
        let mut fields = line.split(',').map(str::trim);
        let at_ms = fields.next().with_context(place)?.parse();
        let joins = fields.next().with_context(place)?.parse();
        let leaves = fields.next().map_or(Ok(0), str::parse);
        flows.push(Flow {
            at_ms: at_ms.with_context(place)?,
            joins: joins.with_context(place)?,
            leaves: leaves.with_context(place)?,
        });
    }
    Ok(flows)
}
