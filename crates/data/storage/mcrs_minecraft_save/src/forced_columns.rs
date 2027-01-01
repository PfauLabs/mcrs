use std::path::Path;

use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_voxel::ColumnPos;
use serde::Deserialize;

use crate::level::{SaveError, parse_saved_data, read_bytes};

const FORCED: &str = "minecraft:forced";

#[derive(Deserialize)]
struct TicketData {
    #[serde(default)]
    tickets: Vec<Ticket>,
}

#[derive(Deserialize)]
struct Ticket {
    #[serde(rename = "type")]
    ticket_type: ResourceLocationBuf,
    chunk_pos: [i32; 2],
}

pub fn read_forced_columns(dimension: &Path) -> Result<Vec<ColumnPos>, SaveError> {
    let path = dimension.join("data/minecraft/chunk_tickets.dat");
    let TicketData { tickets } = match read_bytes(&path) {
        Ok(bytes) => parse_saved_data(&bytes, &path)?,
        Err(SaveError::Missing { .. }) => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    Ok(tickets
        .into_iter()
        .filter(|ticket| ticket.ticket_type.as_str() == FORCED)
        .map(
            |Ticket {
                 chunk_pos: [x, z], ..
             }| ColumnPos::new(x, z),
        )
        .collect())
}
