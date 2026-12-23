use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum OptionsError {
    #[error("{0} needs a value")]
    NoValue(String),
    #[error("--radius is a positive number of chunks")]
    Radius,
    #[error("--reps is a positive number")]
    Reps,
    #[error("unknown argument {0}")]
    Unknown(String),
}

pub struct Options {
    pub radius: i32,
    pub reps: u32,
    pub json: Option<PathBuf>,
    pub bin: Option<PathBuf>,
    pub cpus: Option<String>,
}

impl Options {
    pub const USAGE: &'static str = "usage: cargo run -p genbench --release -- [--radius R] [--reps N] [--json PATH] [--bin PATH] [--cpus LIST]";

    pub fn parse(args: &[String]) -> Result<Self, OptionsError> {
        let mut options = Self {
            radius: 64,
            reps: 1,
            json: None,
            bin: None,
            cpus: None,
        };
        let mut args = args.iter();
        while let Some(flag) = args.next() {
            let mut value = |name: &str| {
                args.next()
                    .cloned()
                    .ok_or_else(|| OptionsError::NoValue(name.to_owned()))
            };
            match flag.as_str() {
                "--radius" => {
                    options.radius = value(flag)?
                        .parse()
                        .ok()
                        .filter(|radius| *radius > 0)
                        .ok_or(OptionsError::Radius)?;
                }
                "--reps" => {
                    options.reps = value(flag)?
                        .parse()
                        .ok()
                        .filter(|reps| *reps > 0)
                        .ok_or(OptionsError::Reps)?;
                }
                "--json" => options.json = Some(value(flag)?.into()),
                "--bin" => options.bin = Some(value(flag)?.into()),
                "--cpus" => options.cpus = Some(value(flag)?),
                other => return Err(OptionsError::Unknown(other.to_owned())),
            }
        }
        Ok(options)
    }
}
