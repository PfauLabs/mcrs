use serde::{Deserialize, Serialize};

pub const PACKET_KINDS: usize = 5;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct TickRecord {
    pub start_us: u64,
    pub planned_us: u64,
    pub update_us: u64,
    pub delivery_us: u64,
    pub probe_us: u64,
    pub passes_us: u64,
    pub passes: u64,
    pub next_deadline_us: u64,
    pub end_us: u64,
    pub dimensions_us: u64,
    pub skipped_ticks: u64,
    pub loop_allocations: u64,
    pub edge: EdgeLoad,
}

impl TickRecord {
    pub fn work_us(&self) -> u64 {
        self.update_us + self.delivery_us + self.passes_us
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct EdgeLoad {
    pub login: u32,
    pub configuration: u32,
    pub game: u32,
    pub in_dimension: u32,
    pub queued_packets: u64,
    pub unsent_bytes: u64,
    pub unsent_bytes_max: u64,
    pub connections_behind: u32,
    pub sent_bytes_total: u64,
    pub sent_frames_total: u64,
    pub framing_us_total: u64,
    pub packets_total: [u64; PACKET_KINDS],
    pub encoded_total: u64,
    pub shared_total: u64,
    pub awaited_columns: u64,
    pub queued_columns: u64,
    #[serde(default)]
    pub muxer_lag_ticks: u32,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct ResourceSample {
    pub at_us: u64,
    pub cpu_us: u64,
    pub rss_bytes: u64,
    pub private_bytes: u64,
    pub allocations: u64,
    pub allocated_bytes: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ThreadSample {
    pub at_us: u64,
    pub threads: u32,
    pub open_files: u32,
    pub by_name: Vec<ThreadGroup>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ThreadGroup {
    pub name: String,
    pub threads: u32,
    pub cpu_us: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpanTotal {
    pub at_us: u64,
    pub name: String,
    pub count: u64,
    pub total_us: u64,
    pub self_us: u64,
    pub max_us: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LongSpan {
    pub at_us: u64,
    pub name: String,
    pub thread: String,
    pub total_us: u64,
    pub self_us: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SpanRecords {
    pub totals: Vec<SpanTotal>,
    pub long: Vec<LongSpan>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ServerSeries {
    pub ticks: Vec<TickRecord>,
    pub resources: Vec<ResourceSample>,
    pub threads: Vec<ThreadSample>,
    pub spans: SpanRecords,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JoinKind {
    Baseline,
    Burst,
    Rejoin,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JoinRecord {
    pub bot: usize,
    pub protocol: i32,
    pub kind: JoinKind,
    pub scheduled_us: u64,
    pub started_us: u64,
    pub connected_us: Option<u64>,
    pub login_us: Option<u64>,
    pub configured_us: Option<u64>,
    pub play_us: Option<u64>,
    pub position_us: Option<u64>,
    pub spawn_us: Option<u64>,
    pub loaded_us: Option<u64>,
    pub columns: u32,
    pub failures: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct ClientSample {
    pub at_us: u64,
    pub online: u64,
    pub shown_players: u64,
    pub shown_players_max: u64,
    pub received_bytes: u64,
    pub sent_bytes: u64,
    pub bot_ticks: u64,
    pub late_bot_ticks: u64,
    pub most_late_us: u64,
    pub cpu_us: u64,
    pub rss_bytes: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Loss {
    pub at_us: u64,
    pub bot: usize,
    pub reason: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PacketCount {
    pub name: String,
    pub count: u64,
    pub bytes: u64,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Probe {
    pub scheduled_us: u64,
    pub answered_us: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Warmup,
    Baseline,
    Burst,
    Drain,
    Steady,
    Disconnect,
    Recovery,
}

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Self::Warmup => "warmup",
            Self::Baseline => "baseline",
            Self::Burst => "burst",
            Self::Drain => "drain",
            Self::Steady => "steady",
            Self::Disconnect => "disconnect",
            Self::Recovery => "recovery",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct PhaseWindow {
    pub phase: Phase,
    pub from_us: u64,
    pub to_us: u64,
}

impl PhaseWindow {
    pub fn holds(&self, at_us: u64) -> bool {
        (self.from_us..self.to_us).contains(&at_us)
    }

    pub fn seconds(&self) -> f64 {
        self.to_us.saturating_sub(self.from_us) as f64 / 1e6
    }
}
