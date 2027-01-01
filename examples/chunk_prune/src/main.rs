mod arguments;
mod chunk_mask;
mod commit;
mod dimension;
mod inhabited_time;
mod leftovers;
mod prune;
mod report;
mod scan;

use std::env;
use std::process::ExitCode;

use anyhow::ensure;
use mcrs_minecraft_save::{SaveLock, read_forced_columns};

use crate::arguments::{Arguments, Mode};
use crate::dimension::Dimension;

fn main() -> ExitCode {
    run().unwrap_or_else(|error| {
        eprintln!("Error: {error:#}");
        ExitCode::FAILURE
    })
}

fn run() -> anyhow::Result<ExitCode> {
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
    let mut status = ExitCode::SUCCESS;
    for dimension in &dimensions {
        match read_forced_columns(&dimension.directory) {
            Ok(forced) => println!("{}", prune::prune(dimension, &arguments, &forced)?),
            Err(error) => {
                eprintln!("Error: {}: {error}", dimension.name);
                status = ExitCode::FAILURE;
            }
        }
    }
    Ok(status)
}
