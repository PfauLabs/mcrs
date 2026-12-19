use std::collections::BTreeMap;
use std::sync::LazyLock;

use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::PacketSide;
use mcrs_minecraft_protocol_translation_core::Schema;
use serde::Deserialize;

use crate::assets::read;

#[derive(Deserialize)]
pub struct SchemaFile {
    pub reports: BTreeMap<String, String>,
}

#[derive(Deserialize)]
pub struct BlocksFile {
    pub blocks: Vec<BlockRow>,
}

#[derive(Deserialize, PartialEq)]
pub struct BlockRow {
    pub name: String,
    pub first_state: u32,
    pub default_offset: u32,
    pub properties: Vec<PropertyRow>,
}

#[derive(Deserialize, PartialEq)]
pub struct PropertyRow {
    pub name: String,
    pub values: Vec<String>,
}

pub struct Reports {
    pub schema: SchemaFile,
    pub blocks: BlocksFile,
}

static REPORTS: LazyLock<Vec<Reports>> = LazyLock::new(|| {
    Schema::all()
        .map(|schema| Reports {
            schema: read(schema.protocol(), "schema.json"),
            blocks: read(schema.protocol(), "blocks.json"),
        })
        .collect()
});

pub fn of(schema: Schema) -> &'static Reports {
    let index = Schema::all().position(|other| other == schema).unwrap();
    &REPORTS[index]
}

pub fn packet_table(state: ConnectionState, side: PacketSide) -> String {
    let state = match state {
        ConnectionState::Handshaking => "handshake",
        ConnectionState::Status => "status",
        ConnectionState::Login => "login",
        ConnectionState::Configuration => "configuration",
        ConnectionState::Game => "play",
    };
    let side = match side {
        PacketSide::Clientbound => "clientbound",
        PacketSide::Serverbound => "serverbound",
    };
    format!("{state}/{side}")
}

pub fn oldest() -> Schema {
    Schema::all().next().unwrap()
}
