#![cfg_attr(windows, feature(windows_unix_domain_sockets))]
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::indexing_slicing,
    reason = "MCP messages and tool arguments are open JSON objects, and indexing a JSON value yields null instead of a panic"
)]

mod control;
mod error;
mod handle;
mod launch;
mod log_file;
mod operators;
mod output;
mod rpc;
mod screenshot;
mod tools;
#[cfg(unix)]
mod unix_process;
#[cfg(windows)]
mod windows_process;

use std::process::ExitCode;

use serde_json::Value;

use crate::handle::Supervisor;
use crate::output::Output;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1).peekable();
    #[expect(
        clippy::disallowed_methods,
        reason = "the session of a command-line call comes from the shell of the agent"
    )]
    let session = args
        .next_if_eq("--session")
        .and_then(|_| args.next())
        .or_else(|| std::env::var("MCRS_MCP_SESSION").ok());
    let args: Vec<String> = args.collect();
    let workdir = match std::env::current_dir() {
        Ok(workdir) => workdir,
        Err(error) => {
            eprintln!("the working directory is unknown: {error}");
            return ExitCode::FAILURE;
        }
    };
    if args.first().is_some_and(|word| word == handle::WATCHDOG) {
        handle::stop_when_input_ends();
        return ExitCode::SUCCESS;
    }
    #[cfg(windows)]
    if let [word, pid] = args.as_slice()
        && word == windows_process::INTERRUPT
    {
        let sent = pid
            .parse()
            .map_err(std::io::Error::other)
            .and_then(windows_process::interrupt);
        return match sent {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        };
    }
    let Some(tool) = args.first() else {
        let mut supervisor = match Supervisor::serving(workdir) {
            Ok(supervisor) => supervisor,
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::FAILURE;
            }
        };
        rpc::serve(&tools::list(), |name, arguments| {
            output::to_mcp(tools::call(&mut supervisor, name, arguments))
        });
        return ExitCode::SUCCESS;
    };
    if tool == "help" || tool == "--help" {
        for tool in tools::list().as_array().into_iter().flatten() {
            println!(
                "{}: {}",
                tool["name"].as_str().unwrap_or_default(),
                tool["description"].as_str().unwrap_or_default()
            );
        }
        return ExitCode::SUCCESS;
    }
    let arguments: Value = match args.get(1).map(|json| serde_json::from_str(json)) {
        None => Value::Null,
        Some(Ok(arguments)) => arguments,
        Some(Err(error)) => {
            eprintln!("the arguments are not JSON: {error}");
            return ExitCode::FAILURE;
        }
    };
    match tools::call(
        &mut Supervisor::command_line(workdir, session),
        tool,
        &arguments,
    ) {
        Ok(Output::Text(text)) => println!("{text}"),
        Ok(Output::Image { path, caption, .. }) => {
            println!("{}", path.display());
            if !caption.is_empty() {
                println!("{caption}");
            }
        }
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
