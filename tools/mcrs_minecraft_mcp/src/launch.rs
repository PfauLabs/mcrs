use std::net::IpAddr;
use std::net::Ipv4Addr;
use std::net::Ipv6Addr;
use std::net::SocketAddr;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

use mcrs_minecraft_dev_machine::free_port;
use serde_json::Value;

use crate::error::McpError;
use crate::handle::Handle;
use crate::handle::Kind;
use crate::handle::Launch;
use crate::handle::RunDir;
use crate::handle::Supervisor;
use crate::operators;

#[cfg(unix)]
pub const SERVER_KINDS: &[&str] = &["mcrs", "vanilla"];
#[cfg(windows)]
pub const SERVER_KINDS: &[&str] = &["mcrs"];

pub fn build(workdir: &Path, targets: &[&str]) -> Result<String, McpError> {
    if !workdir.join("Cargo.toml").is_file() {
        return Ok(format!(
            "{} has no Cargo.toml: using its built binaries",
            workdir.display()
        ));
    }
    let start = Instant::now();
    let mut builds: Vec<&[&str]> = Vec::new();
    for target in targets {
        match *target {
            "server" => builds.push(&["-p", "mcrs", "--bin", "mcrs"]),
            "client" => builds.push(&[
                "-p",
                "mcrs_minecraft_client",
                "--bin",
                "mcrs_minecraft_client",
                "--features",
                "control",
            ]),
            other => {
                return Err(McpError::UnknownTarget {
                    target: other.to_owned(),
                });
            }
        }
    }
    for args in builds {
        let output = Command::new("cargo")
            .current_dir(workdir)
            .args(["build", "--profile", "visual"])
            .args(args)
            .output()
            .map_err(McpError::CargoSpawn)?;
        if !output.status.success() {
            return Err(McpError::BuildFailed(first_errors(
                &String::from_utf8_lossy(&output.stderr),
            )));
        }
    }
    Ok(format!("ok in {} s", start.elapsed().as_secs()))
}

fn first_errors(stderr: &str) -> String {
    let from = if stderr.starts_with("error") {
        0
    } else {
        stderr.find("\nerror").map_or(0, |at| at + 1)
    };
    let lines: Vec<&str> = stderr
        .get(from..)
        .unwrap_or_default()
        .lines()
        .take(30)
        .collect();
    lines.join("\n")
}

pub struct ServerOptions<'a> {
    pub world: Option<&'a str>,
    pub seed: Option<&'a str>,
    pub gamemode: Option<&'a str>,
    pub ops: Vec<&'a str>,
    pub env: Vec<(String, String)>,
}

pub fn server(
    supervisor: &mut Supervisor,
    workdir: &Path,
    options: ServerOptions<'_>,
) -> Result<Handle, McpError> {
    let run = RunDir::create(Kind::Server)?;
    let port = free_port().map_err(McpError::PortProbe)?;
    let mut env = vec![
        asset_root(workdir),
        ("MCRS_BIND_ADDRESS".to_owned(), "127.0.0.1".to_owned()),
        ("MCRS_PORT".to_owned(), port.to_string()),
        ("MCRS_ONLINE_MODE".to_owned(), "off".to_owned()),
    ];
    env.extend(
        options
            .seed
            .map(|seed| ("MCRS_WORLD_SEED".to_owned(), seed.to_owned())),
    );
    env.extend(
        options
            .gamemode
            .map(|mode| ("MCRS_DEFAULT_GAMEMODE".to_owned(), mode.to_owned())),
    );
    env.extend(options.env);
    let address = Some(reachable_address(&env, port));
    supervisor.spawn(Launch {
        kind: Kind::Server,
        program: workdir.join("target/visual/mcrs"),
        workdir,
        args: options.world.map(str::to_owned).into_iter().collect(),
        env,
        address,
        control: None,
        run: &run,
    })
}

pub fn vanilla(
    supervisor: &mut Supervisor,
    workdir: &Path,
    options: &ServerOptions<'_>,
) -> Result<Handle, McpError> {
    let fetch = Command::new(workdir.join("tools/vanilla-server/run.sh"))
        .arg("fetch")
        .output()
        .map_err(McpError::VanillaFetch)?;
    let jar = String::from_utf8_lossy(&fetch.stdout).trim().to_owned();
    if !fetch.status.success() || jar.is_empty() {
        return Err(McpError::VanillaJarMissing {
            stderr: String::from_utf8_lossy(&fetch.stderr).trim().to_owned(),
        });
    }
    let run = RunDir::create(Kind::Vanilla)?;
    let port = free_port().map_err(McpError::PortProbe)?;
    let write = |name: &str, text: &str| {
        std::fs::write(run.path().join(name), text).map_err(McpError::RunFile)
    };
    write("eula.txt", "eula=true\n")?;
    write("server.properties", &vanilla_properties(port, options))?;
    write("ops.json", &operators::operators_json(&options.ops))?;
    supervisor.spawn(Launch {
        kind: Kind::Vanilla,
        program: PathBuf::from("java"),
        workdir,
        args: ["-Xmx2G", "-jar", &jar, "nogui"]
            .map(str::to_owned)
            .to_vec(),
        env: options.env.clone(),
        address: Some((Ipv4Addr::LOCALHOST, port).into()),
        control: None,
        run: &run,
    })
}

#[cfg(unix)]
fn names_an_env_var(key: &str, name: &str) -> bool {
    key == name
}

#[cfg(windows)]
fn names_an_env_var(key: &str, name: &str) -> bool {
    key.eq_ignore_ascii_case(name)
}

fn reachable_address(env: &[(String, String)], free_port: u16) -> SocketAddr {
    let last = |name: &str| {
        let (_, value) = env.iter().rfind(|(key, _)| names_an_env_var(key, name))?;
        Some(value.trim())
    };
    let ip = match last("MCRS_BIND_ADDRESS").and_then(|ip| ip.parse().ok()) {
        Some(IpAddr::V6(ip)) if ip.is_unspecified() => Ipv6Addr::LOCALHOST.into(),
        Some(ip) if !ip.is_unspecified() => ip,
        _ => Ipv4Addr::LOCALHOST.into(),
    };
    let port = last("MCRS_PORT").and_then(|port| port.parse().ok());
    SocketAddr::new(ip, port.unwrap_or(free_port))
}

fn vanilla_properties(port: u16, options: &ServerOptions<'_>) -> String {
    format!(
        "online-mode=false\nwhite-list=false\nenforce-whitelist=false\nserver-ip=127.0.0.1\nserver-port={port}\n\
level-seed={}\ngamemode={}\nforce-gamemode=true\nview-distance=6\nsimulation-distance=6\nspawn-protection=0\n\
enforce-secure-profile=false\nenable-rcon=false\nenable-query=false\n",
        options.seed.unwrap_or("42"),
        options.gamemode.unwrap_or("creative"),
    )
}

pub fn client(
    supervisor: &mut Supervisor,
    workdir: &Path,
    server: &Handle,
    options: ClientOptions<'_>,
) -> Result<Handle, McpError> {
    let address = server.address.ok_or_else(|| McpError::NotAServer {
        id: server.id.clone(),
    })?;
    let run = RunDir::create(Kind::Client)?;
    let dir = run.path().display().to_string();
    let mut env = vec![
        asset_root(workdir),
        ("MCRS_SERVER".to_owned(), address.to_string()),
        ("MCRS_GAME_DIR".to_owned(), dir.clone()),
        (
            "MCRS_SCREENSHOT_DIR".to_owned(),
            format!("{dir}/screenshots"),
        ),
    ];
    env.extend(
        options
            .username
            .map(|name| ("MCRS_USERNAME".to_owned(), name.to_owned())),
    );
    if let ClientDisplay::Offscreen(size) = options.display {
        env.push(("MCRS_OFFSCREEN".to_owned(), size.to_owned()));
    }
    env.extend(options.env);
    let control = run.path().join("control.sock");
    let mut args = vec!["--control".to_owned(), control.display().to_string()];
    if let ClientDisplay::Headless = options.display {
        args.push("--headless".to_owned());
    }
    supervisor.spawn(Launch {
        kind: Kind::Client,
        program: workdir.join("target/visual/mcrs_minecraft_client"),
        workdir,
        args,
        env,
        address: None,
        control: Some(control),
        run: &run,
    })
}

pub struct ClientOptions<'a> {
    pub username: Option<&'a str>,
    pub display: ClientDisplay<'a>,
    pub env: Vec<(String, String)>,
}

pub enum ClientDisplay<'a> {
    Window,
    Offscreen(&'a str),
    Headless,
}

pub fn env_of(value: &Value) -> Vec<(String, String)> {
    value.as_object().map_or_else(Vec::new, |map| {
        map.iter()
            .map(|(key, value)| {
                let text = value
                    .as_str()
                    .map_or_else(|| value.to_string(), str::to_owned);
                (key.clone(), text)
            })
            .collect()
    })
}

fn asset_root(workdir: &Path) -> (String, String) {
    ("BEVY_ASSET_ROOT".to_owned(), workdir.display().to_string())
}
