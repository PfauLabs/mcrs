use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::{Context, bail};

const USAGE: &str = "usage: mcrs_minecraft_chunk_prune \
    <world> [--max-ticks <ticks>] [--radius <chunks, 0 to 255>] [--apply]";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Report,
    Apply,
}

pub struct Arguments {
    pub world: PathBuf,
    pub max_ticks: u64,
    pub radius: u8,
    pub mode: Mode,
}

impl Arguments {
    pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> anyhow::Result<Self> {
        let mut world = None;
        let mut max_ticks = 0;
        let mut radius = 1;
        let mut mode = Mode::Report;
        let mut arguments = arguments.into_iter();
        while let Some(argument) = arguments.next() {
            let mut number = |name: &str| {
                arguments
                    .next()
                    .map(|value| value.to_string_lossy().into_owned())
                    .with_context(|| format!("{name} needs a value\n{USAGE}"))
            };
            match argument.to_str() {
                Some(name @ "--max-ticks") => {
                    let text = number(name)?;
                    max_ticks = text
                        .parse()
                        .with_context(|| format!("{name} {text}\n{USAGE}"))?;
                }
                Some(name @ "--radius") => {
                    let text = number(name)?;
                    radius = text
                        .parse()
                        .with_context(|| format!("{name} {text}\n{USAGE}"))?;
                }
                Some("--apply") => mode = Mode::Apply,
                Some(name) if name.starts_with("--") => {
                    bail!("unknown argument {name}\n{USAGE}")
                }
                _ if world.is_none() => world = Some(PathBuf::from(argument)),
                _ => bail!("more than one world\n{USAGE}"),
            }
        }
        Ok(Self {
            world: world.context(USAGE)?,
            max_ticks,
            radius,
            mode,
        })
    }
}
