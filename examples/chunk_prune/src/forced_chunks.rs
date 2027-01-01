use std::fs;
use std::io::ErrorKind;

use anyhow::{Context, bail};
use mcrs_minecraft_nbt::{Budget, Compound, TagRef};
use mcrs_minecraft_nbt_serde::{DEFAULT_INFLATE_LIMIT, from_gzip};
use mcrs_voxel::ColumnPos;

use crate::dimension::Dimension;

const FORCED: &str = "minecraft:forced";

pub fn read(dimension: &Dimension) -> anyhow::Result<Vec<ColumnPos>> {
    let path = dimension.directory.join("data/minecraft/chunk_tickets.dat");
    let bytes = match fs::read(&path) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        bytes => bytes.with_context(|| path.display().to_string())?,
    };
    from_gzip(
        bytes.as_slice(),
        DEFAULT_INFLATE_LIMIT,
        &mut Budget::unlimited(),
    )
    .map_err(anyhow::Error::from)
    .and_then(|root| forced_chunks(&root))
    .with_context(|| path.display().to_string())
}

fn forced_chunks(root: &Compound) -> anyhow::Result<Vec<ColumnPos>> {
    let data = root.get_compound("data").context("no compound data")?;
    let Some(tickets) = data.get("tickets") else {
        return Ok(Vec::new());
    };
    let tickets = tickets.as_list().context("data.tickets is not a list")?;
    let mut forced = Vec::new();
    for ticket in tickets.iter() {
        let ticket = ticket.as_compound().context("a ticket is not a compound")?;
        let kind = ticket
            .get_str("type")
            .context("a ticket has no string type")?;
        if kind == FORCED {
            let position: Option<Vec<i32>> = match ticket.get("chunk_pos") {
                Some(TagRef::IntArray(position)) => Some(position.iter().collect()),
                Some(TagRef::List(position)) => position
                    .iter()
                    .map(|element| match element {
                        TagRef::Int(coordinate) => Some(coordinate),
                        _ => None,
                    })
                    .collect(),
                _ => None,
            };
            let Some(&[x, z]) = position.as_deref() else {
                bail!("a forced ticket has no readable chunk_pos");
            };
            forced.push(ColumnPos::new(x, z));
        }
    }
    Ok(forced)
}
