mod arguments;
mod chunk_mask;
mod commit;
mod dimension;
mod forced_chunks;
mod inhabited_time;
mod leftovers;
mod prune;
mod report;
mod scan;

use std::env;
use std::process::ExitCode;

use anyhow::ensure;
use mcrs_minecraft_save::SaveLock;

use crate::arguments::{Arguments, Mode};
use crate::dimension::Dimension;

fn main() -> ExitCode {
    match run() {
        Ok(Outcome::Complete) => ExitCode::SUCCESS,
        Ok(Outcome::DimensionFailed) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("Error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Complete,
    DimensionFailed,
}

fn run() -> anyhow::Result<Outcome> {
    let arguments = Arguments::parse(env::args_os().skip(1))?;
    let world = &arguments.world;
    let dimensions = Dimension::find_all(world)?;
    ensure!(
        !dimensions.is_empty(),
        "{}: no dimension with a region folder",
        world.display()
    );
    let lock = match arguments.mode {
        Mode::Apply => Some(SaveLock::take(world)?),
        Mode::Report => SaveLock::share(world)?,
    };
    if lock.is_none() {
        eprintln!(
            "Warning: {}: no session.lock, so nothing stops a server that writes to the world",
            world.display()
        );
    }
    let mut outcome = Outcome::Complete;
    for dimension in &dimensions {
        match forced_chunks::read(dimension) {
            Ok(forced) => println!("{}", prune::prune(dimension, &arguments, &forced)?),
            Err(error) => {
                eprintln!("Error: {}: {error:#}", dimension.name);
                outcome = Outcome::DimensionFailed;
            }
        }
    }
    Ok(outcome)
}
