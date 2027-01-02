use std::path::PathBuf;
use std::time::Duration;

use mcrs_minecraft_client_control::Reply;
use regex::Regex;
use serde_json::Value;
use serde_json::json;

use crate::arguments;
use crate::arguments::Commands;
use crate::arguments::Level;
use crate::arguments::read;
use crate::control;
use crate::control::Session;
use crate::error::McpError;
use crate::handle::Handle;
use crate::handle::Kind;
use crate::handle::RunDir;
use crate::handle::Supervisor;
use crate::launch;
use crate::launch::ClientDisplay;
use crate::launch::ClientOptions;
use crate::launch::ServerOptions;
use crate::log_file;
use crate::log_file::Waited;
use crate::output::Output;
use crate::screenshot;

const DEFAULT_OFFSCREEN: &str = "1280x720";

const WAIT_TIMEOUT_S: u64 = 120;

pub fn list() -> Value {
    let workdir = json!({ "type": "string", "description": "absolute path of the worktree; default: where the MCP server started" });
    let id = json!({ "type": "string", "description": "handle id, for example s1" });
    let env = json!({ "type": "object", "description": "extra environment, for example {\"MCRS_VIEW\":\"8\"}" });
    json!([
        tool(
            "build",
            "cargo build --profile visual of the server and the client (with the control feature that client_state and client_input need) in workdir; returns ok or the first error lines",
            json!({ "workdir": workdir, "targets": { "type": "array", "items": { "enum": ["server", "client"] } } }),
            &[]
        ),
        tool(
            "server_start",
            "build the mcrs server, then start it on a free port in its own run directory; then wait for server_ready. kind=vanilla (not on Windows) starts the pinned vanilla server (EULA accepted)",
            json!({ "workdir": workdir, "kind": { "enum": launch::SERVER_KINDS }, "world": { "type": "string", "description": "world folder (mcrs only)" },
                    "seed": { "type": "string" }, "gamemode": { "type": "string" }, "env": env,
                    "ops": { "type": "array", "items": { "type": "string" }, "description": "player names made operators (vanilla only)" } }),
            &[]
        ),
        tool(
            "client_start",
            "build the client with the control feature and start it against a server handle; it draws off screen by default, so screenshot and client_input work with no window; then wait for world_ready",
            json!({ "workdir": workdir, "server": id, "username": { "type": "string" },
                    "offscreen": { "type": "string", "description": "size of the off-screen image as WIDTHxHEIGHT; default 1280x720" },
                    "window": { "type": "boolean", "description": "open an OS window instead of the off-screen image; default false" },
                    "headless": { "type": "boolean", "description": "no window and no renderer, so screenshot does not work; default false" }, "env": env }),
            &["server"]
        ),
        tool(
            "client_state",
            "read the client state as JSON: ready, player, target (the entity or block under the crosshair), entities [radius], block X Y Z, screen (the open screens top first with the component names of each, the cursor grab, the image width and height in pixels and the GUI scale)",
            json!({ "id": id, "query": { "type": "string", "description": "for example player, screen, entities 16, block 0 64 0" } }),
            &["id", "query"]
        ),
        tool(
            "client_input",
            "run input actions on the client in order, each returns when done; for example [\"key Escape\"] opens the pause screen and [\"click 640 269\"] clicks the pixel 640,269 of the full-size off-screen image (origin top left, not the max_px copy of screenshot); actions: look YAW PITCH, look_at X Y Z, look_entity ID, hold KEYS TICKS (keys: forward,back,left,right,jump,sneak,sprint), attack [TICKS], slot N, chat TEXT, command TEXT, key KEYS [FRAMES] (key names in any case joined with +, such as e, 1, f3, escape, enter, tab, f3+f4; held FRAMES frames, default 1), press KEYS and release KEYS (held across calls), pointer X Y, click X Y [left|right|middle] [shift], scroll N (wheel notches, positive is up), type TEXT",
            json!({ "id": id, "actions": { "type": "array", "items": { "type": "string" } } }),
            &["id", "actions"]
        ),
        tool(
            "stop",
            "stop one handle of this session, or all its handles with id=all; force=true stops a handle of another session",
            json!({ "id": id, "force": { "type": "boolean" } }),
            &["id"]
        ),
        tool(
            "list",
            "the running handles of this session, or of every session with everyone=true; drops the handles whose process is gone",
            json!({ "everyone": { "type": "boolean" } }),
            &[]
        ),
        tool(
            "logs",
            "last lines of a handle's log, also after the handle ended, optionally filtered; at most 200",
            json!({ "id": id, "grep": { "type": "string", "description": "regex" }, "level": { "enum": ["error", "warn"] },
                    "limit": { "type": "integer", "description": "default 50" } }),
            &["id"]
        ),
        tool(
            "wait",
            "block until a condition holds, the process exits, or the timeout",
            json!({ "id": id, "until": { "type": "string", "description": "server_ready, client_joined, world_ready (joined, player placed, terrain around it loaded and meshed), on_ground (the own player stands on a block), or a regex for a log line written after the call" },
                    "timeout_s": { "type": "integer", "description": "default 120" } }),
            &["id", "until"]
        ),
        tool(
            "command",
            "wait up to 120 s for server_ready, then run console commands on a server handle in order; returns the reply lines of each as reply, or no_reply when no line came in the window: the console does not mark the end of a command, so this is not proof of no output",
            json!({ "id": id, "commands": { "type": "array", "items": { "type": "string" } },
                    "window_ms": { "type": "integer", "description": "reply window per command, default 2000" } }),
            &["id", "commands"]
        ),
        tool(
            "screenshot",
            "capture the off-screen image (the default) or the window of the client after world_ready; a headless client has no image; returns the image, its file path and the factor that maps a point of a scaled image to click pixels",
            json!({ "id": id, "max_px": { "type": "integer", "description": "default 1024" },
                    "wait": { "type": "boolean", "description": "wait for world_ready first; default true" } }),
            &["id"]
        ),
    ])
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({ "name": name, "description": description,
            "inputSchema": { "type": "object", "properties": properties, "required": required } })
}

fn client_display(arguments: &arguments::ClientStart) -> ClientDisplay<'_> {
    if arguments.headless {
        ClientDisplay::Headless
    } else if arguments.window {
        ClientDisplay::Window
    } else {
        ClientDisplay::Offscreen(arguments.offscreen.as_deref().unwrap_or(DEFAULT_OFFSCREEN))
    }
}

pub fn call(supervisor: &mut Supervisor, name: &str, args: &Value) -> Result<Output, McpError> {
    match name {
        "build" => {
            let arguments::Build { workdir, targets } = read(args)?;
            let targets: Vec<&str> = targets.iter().map(String::as_str).collect();
            launch::build(&workdir_of(supervisor, workdir), &targets).map(Output::Text)
        }
        "server_start" => start_server(supervisor, read(args)?),
        "client_start" => start_client(supervisor, read(args)?),
        "stop" => {
            let arguments::Stop { id, force } = read(args)?;
            let handles = if id == "all" {
                Handle::all()
                    .into_iter()
                    .filter(|handle| supervisor.owns(handle) && handle.alive())
                    .collect()
            } else {
                let handle = Handle::load(&id)?;
                if !supervisor.owns(&handle) && !force {
                    return Err(McpError::ForeignSession {
                        id: handle.id,
                        session: handle.session,
                    });
                }
                vec![handle]
            };
            stop_all(&handles)
        }
        "list" => listed(supervisor, read::<arguments::List>(args)?.everyone),
        "logs" => {
            let arguments::Logs {
                id,
                grep,
                level,
                limit,
            } = read(args)?;
            let run = RunDir::open(&id)?;
            let pattern = match level {
                Some(Level::Error) => Some("ERROR|panicked"),
                Some(Level::Warn) => Some("ERROR|WARN|panicked"),
                None => grep.as_deref(),
            };
            let filter = pattern.map(regex).transpose()?;
            let limit = usize::try_from(limit.unwrap_or(50).min(200)).unwrap_or(50);
            let lines = log_file::lines(&run.log(), 0);
            Ok(Output::Text(
                log_file::tail(&lines, filter.as_ref(), limit).join("\n"),
            ))
        }
        "wait" => {
            let arguments::Wait {
                id,
                until,
                timeout_s,
            } = read(args)?;
            let timeout = Duration::from_secs(timeout_s.unwrap_or(WAIT_TIMEOUT_S));
            wait(&Handle::load(&id)?, &until, timeout)
        }
        "command" => {
            let arguments::Command {
                id,
                commands,
                window_ms,
            } = read(args)?;
            let commands = match commands {
                Commands::One(command) => vec![command],
                Commands::Many(commands) => commands,
            };
            let window = Duration::from_millis(window_ms.unwrap_or(2000));
            run_commands(&Handle::load(&id)?, &commands, window)
        }
        "screenshot" => {
            let arguments::Screenshot { id, max_px, wait } = read(args)?;
            ready_shot(
                &Handle::load(&id)?,
                wait.unwrap_or(true),
                max_px.unwrap_or(1024),
            )
        }
        "client_state" => {
            let arguments::ClientState { id, query } = read(args)?;
            let handle = Handle::load(&id)?;
            let mut session = Session::open(&handle)?;
            session
                .ask(
                    query.as_deref().unwrap_or("player"),
                    Duration::from_secs(10),
                )
                .map(Output::Text)
        }
        "client_input" => {
            let arguments::ClientInput { id, actions } = read(args)?;
            run_actions(&Handle::load(&id)?, &actions)
        }
        other => Err(McpError::UnknownTool {
            name: other.to_owned(),
        }),
    }
}

fn workdir_of(supervisor: &Supervisor, workdir: Option<PathBuf>) -> PathBuf {
    workdir.unwrap_or_else(|| supervisor.workdir.clone())
}

fn stop_all(handles: &[Handle]) -> Result<Output, McpError> {
    let results: Vec<Result<String, McpError>> = std::thread::scope(|scope| {
        let stops: Vec<_> = handles
            .iter()
            .map(|handle| scope.spawn(|| handle.stop()))
            .collect();
        stops
            .into_iter()
            .map(|stop| {
                stop.join()
                    .unwrap_or_else(|_| Err(McpError::Stop("a stop panicked".to_owned())))
            })
            .collect()
    });
    let failed = results.iter().any(Result::is_err);
    let report: Vec<String> = handles
        .iter()
        .zip(results)
        .map(|(handle, result)| match result {
            Ok(state) => format!("{} {state}", handle.id),
            Err(error) => error.to_string(),
        })
        .collect();
    let report = report.join("\n");
    if failed {
        Err(McpError::Stop(report))
    } else {
        Ok(Output::Text(report))
    }
}

fn start_server(
    supervisor: &mut Supervisor,
    arguments: arguments::ServerStart,
) -> Result<Output, McpError> {
    let workdir = workdir_of(supervisor, arguments.workdir);
    let kind = arguments.kind.as_deref().unwrap_or("mcrs");
    if !launch::SERVER_KINDS.contains(&kind) {
        return Err(McpError::UnknownServerKind {
            kind: kind.to_owned(),
        });
    }
    let options = ServerOptions {
        world: arguments.world.as_deref(),
        seed: arguments.seed.as_deref(),
        gamemode: arguments.gamemode.as_deref(),
        ops: arguments.ops.iter().map(String::as_str).collect(),
        env: launch::env_of(&arguments.env),
    };
    let started = if kind == "vanilla" {
        launch::vanilla(supervisor, &workdir, &options)?
    } else {
        launch::build(&workdir, &["server"])?;
        launch::server(supervisor, &workdir, options)?
    };
    Ok(started_text(&started))
}

fn start_client(
    supervisor: &mut Supervisor,
    mut arguments: arguments::ClientStart,
) -> Result<Output, McpError> {
    let workdir = workdir_of(supervisor, arguments.workdir.take());
    let server = Handle::load(&arguments.server)?;
    let options = ClientOptions {
        username: arguments.username.as_deref(),
        display: client_display(&arguments),
        env: launch::env_of(&arguments.env),
    };
    launch::build(&workdir, &["client"])?;
    let started = launch::client(supervisor, &workdir, &server, options)?;
    Ok(started_text(&started))
}

fn listed(supervisor: &Supervisor, everyone: bool) -> Result<Output, McpError> {
    let mut rows = Vec::new();
    for handle in Handle::all() {
        if !everyone && !supervisor.owns(&handle) {
            continue;
        }
        if !handle.alive() {
            handle.forget()?;
            continue;
        }
        let row = json!({ "id": handle.id, "kind": handle.kind, "port": handle.port(), "age_s": handle.age_s(),
                          "workdir": handle.workdir, "session": handle.session });
        rows.push(row.to_string());
    }
    Ok(Output::Text(rows.join("\n")))
}

fn wait(handle: &Handle, until: &str, timeout: Duration) -> Result<Output, McpError> {
    let probe: Option<(&str, fn(&Reply) -> bool)> = match (handle.kind, until) {
        (Kind::Client, "world_ready") => Some(("ready", control::world_ready)),
        (Kind::Client, "on_ground") => Some(("player", control::on_ground)),
        _ => None,
    };
    if let Some((request, reached)) = probe {
        return control::wait_until(handle, request, timeout, reached).map(Output::Text);
    }
    let (pattern, from) = match condition(handle.kind, until) {
        Some(condition) => (condition, 0),
        None => (until, log_file::len(&handle.log())),
    };
    wait_line(handle, pattern, from, timeout).map(Output::Text)
}

fn wait_line(
    handle: &Handle,
    pattern: &str,
    from: usize,
    timeout: Duration,
) -> Result<String, McpError> {
    match log_file::wait(handle, &regex(pattern)?, from, timeout) {
        Waited::Matched(line) => Ok(line),
        Waited::TimedOut(tail) => Err(McpError::LogTimeout { tail }),
        Waited::Exited(tail) => Err(McpError::LogExited {
            id: handle.id.clone(),
            tail,
        }),
    }
}

fn run_commands(
    handle: &Handle,
    commands: &[String],
    window: Duration,
) -> Result<Output, McpError> {
    if let Some(ready) = condition(handle.kind, "server_ready") {
        wait_line(handle, ready, 0, Duration::from_secs(WAIT_TIMEOUT_S))?;
    }
    let mut report = Vec::new();
    for command in commands {
        let from = log_file::len(&handle.log());
        handle.send(command)?;
        let replies = log_file::replies(handle, from, |line| reply(handle.kind, line), window);
        report.push(if replies.is_empty() {
            let waited = format!("no console line within {} ms", window.as_millis());
            json!({ "command": command, "no_reply": waited })
        } else {
            json!({ "command": command, "reply": replies })
        });
    }
    Ok(Output::Text(Value::Array(report).to_string()))
}

fn ready_shot(handle: &Handle, wait: bool, max_px: u32) -> Result<Output, McpError> {
    if wait {
        control::wait_until(
            handle,
            "ready",
            Duration::from_secs(120),
            control::world_ready,
        )?;
    }
    screenshot::capture(handle, max_px)
}

fn run_actions(handle: &Handle, actions: &[String]) -> Result<Output, McpError> {
    let mut session = Session::open(handle)?;
    let mut report = Vec::new();
    for action in actions {
        let reply = session.ask(action, control::timeout_of(action)?)?;
        let failed = matches!(serde_json::from_str(&reply), Ok(Reply::Error(_)));
        report.push(format!("{action} -> {reply}"));
        if failed {
            break;
        }
    }
    Ok(Output::Text(report.join("\n")))
}

fn started_text(handle: &Handle) -> Output {
    Output::Text(
        json!({ "id": handle.id, "pid": handle.process.pid, "port": handle.port(),
                "dir": handle.dir(), "log": handle.log() })
        .to_string(),
    )
}

fn condition(kind: Kind, until: &str) -> Option<&'static str> {
    match (kind, until) {
        (Kind::Server, "server_ready") => Some("the console takes commands"),
        (Kind::Vanilla, "server_ready") => Some(r"Done \(.*\)! For help"),
        (Kind::Client, "client_joined") => Some("mcrs_minecraft_network::join: configured by"),
        _ => None,
    }
}

fn reply(kind: Kind, line: &str) -> Option<String> {
    let text = match kind {
        Kind::Server => line.split_once("mcrs_console: ")?.1,
        Kind::Vanilla => {
            let text = line.split_once("]: ")?.1;
            text.strip_prefix("System chat: ").unwrap_or(text)
        }
        Kind::Client => line,
    };
    Some(text.to_owned())
}

fn regex(pattern: &str) -> Result<Regex, McpError> {
    Regex::new(pattern).map_err(McpError::Pattern)
}
