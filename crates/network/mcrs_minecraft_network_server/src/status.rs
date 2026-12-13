use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use mcrs_minecraft_core::VERSION;
use mcrs_minecraft_protocol::packets::status::clientbound::StatusResponse;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol::{CompressionThreshold, PacketEncoder};
use mcrs_minecraft_text::Text;
use rand::seq::SliceRandom;
use serde::Serialize;
use tokio::sync::watch;

const SERVER_ICON: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../assets/mcrs/server-icon.png"
));

#[must_use]
pub fn default_favicon() -> String {
    format!("data:image/png;base64,{}", STANDARD.encode(SERVER_ICON))
}

pub(crate) struct StatusSettings {
    pub(crate) max_players: u32,
    pub(crate) motd: String,
    pub(crate) favicon: Option<String>,
    pub(crate) hide_online_players: bool,
}

#[derive(Clone, Default)]
pub struct StatusPlayers {
    pub players: Vec<(Uuid, String)>,
}

pub struct StatusFrames {
    pub(crate) sender: watch::Sender<Bytes>,
    pub(crate) settings: StatusSettings,
}

impl StatusFrames {
    pub fn publish(&self, players: &StatusPlayers) -> anyhow::Result<()> {
        self.sender
            .send_replace(status_frame(players, &self.settings)?);
        Ok(())
    }
}

#[derive(Serialize)]
struct Status<'a> {
    version: Version,
    players: Players,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    favicon: Option<&'a str>,
}

#[derive(Serialize)]
struct Version {
    name: String,
    protocol: i32,
}

#[derive(Serialize)]
struct Sample {
    id: Uuid,
    name: String,
}

#[derive(Serialize)]
struct Players {
    max: u32,
    online: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    sample: Vec<Sample>,
}

pub(crate) fn status_frame(
    players: &StatusPlayers,
    settings: &StatusSettings,
) -> anyhow::Result<Bytes> {
    let mut samples = Vec::new();

    if !settings.hide_online_players {
        let n = players.players.len();
        let start = if n > 12 {
            rand::random_range(0..=n - 12)
        } else {
            0
        };
        for (uuid, name) in players.players.iter().skip(start).take(12) {
            samples.push(Sample {
                id: *uuid,
                name: name.clone(),
            });
        }
        samples.shuffle(&mut rand::rng());
    }

    let status = Status {
        version: Version {
            name: VERSION.name.to_owned(),
            protocol: VERSION.protocol_version,
        },
        players: Players {
            max: settings.max_players,
            online: u32::try_from(players.players.len()).unwrap_or(u32::MAX),
            sample: samples,
        },
        description: (!settings.motd.is_empty()).then(|| Text::from(settings.motd.clone())),
        favicon: settings.favicon.as_deref(),
    };
    let json = serde_json::to_string(&status)?;
    let mut encoder = PacketEncoder::new();
    encoder.append_packet(
        &StatusResponse { json: &json },
        CompressionThreshold::default(),
    )?;
    Ok(encoder.take().freeze())
}
