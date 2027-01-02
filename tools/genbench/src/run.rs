use crate::bench_error::BenchError;
use crate::options::Options;
use crate::probe::{self, Faults, Sample};
use crate::region::{self, Verification};
use crate::square;
use crate::supply::{self, Supply};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

const SEED: &str = "-578941029922802438";
const POLL: Duration = Duration::from_millis(25);
const WINDOW: f64 = 1.0;
const ACTIVITY_CPU_S: f64 = 0.3;
const QUIET_CPU_S: f64 = 0.1;
const GENERATION_TIMEOUT: f64 = 1500.0;

#[derive(Serialize)]
struct Report {
    rep: u32,
    radius: i32,
    columns: u32,
    seconds: f64,
    cpu_s: f64,
    columns_per_s: f64,
    cpu_ms_per_column: f64,
    avg_busy_cores: f64,
    peak_rss_mib: f64,
    tick_query_p50_ms: Option<f64>,
    tick_query_p99_ms: Option<f64>,
    minor_faults_per_column: Option<f64>,
    major_faults: Option<u64>,
    startup_cpu_s: f64,
    timed_out: bool,
    clean_stop: bool,
    verification: Verification,
    supply: Supply,
    valid: bool,
}

#[derive(Serialize)]
struct Output<'a> {
    seed: &'static str,
    cpus: Option<&'a str>,
    reps: &'a [Report],
}

pub fn all(root: &Path, options: &Options) -> Result<bool, BenchError> {
    let bin = match &options.bin {
        Some(bin) => bin.canonicalize().map_err(BenchError::file(bin))?,
        None => build(root)?,
    };
    let mut reports = Vec::new();
    for rep in 1..=options.reps {
        let report = once(root, &bin, options, rep)?;
        println!(
            "rep {rep}: {:.1} columns/s, {:.2} cpu-ms/column, {:.2} busy cores, {:.0} MiB peak, tick time from tick query p50 {} p99 {}, verification {}/{} full, valid {}",
            report.columns_per_s,
            report.cpu_ms_per_column,
            report.avg_busy_cores,
            report.peak_rss_mib,
            millis(report.tick_query_p50_ms),
            millis(report.tick_query_p99_ms),
            report.verification.full,
            report.verification.expected,
            report.valid,
        );
        if let Some(faults) = report.minor_faults_per_column {
            println!(
                "       {faults:.1} minor faults/column, {} major",
                report.major_faults.unwrap_or(0)
            );
        }
        let supply = &report.supply;
        println!(
            "       supply: {} generator lines, busy {} ms (receive {}, finish {}, dispatch {}), in flight max {}, queued max {}, ready max {}, parked max {}, {} pack tasks of {} ms, staged max {} B, landed max {}, deferred max {}, held gets max {}",
            supply.generator_lines,
            supply.busy_us / 1000,
            supply.receive_us / 1000,
            supply.finish_us / 1000,
            supply.dispatch_us / 1000,
            supply.in_flight_max,
            supply.queued_max,
            supply.ready_max,
            supply.parked_max,
            supply.pack_tasks,
            supply.pack_work_us / 1000,
            supply.staged_bytes_max,
            supply.cell_landed_max,
            supply.cell_deferred_max,
            supply.cell_held_gets_max,
        );
        println!(
            "       staging: {} columns filled, {} refills, {} evicted, staged max {} entries, {} B per entry",
            supply.fill_columns,
            supply.refills,
            supply.evicted,
            supply.staged_max,
            supply.staged_bytes_per_entry,
        );
        reports.push(report);
    }
    if let Some(path) = &options.json {
        let output = Output {
            seed: SEED,
            cpus: options.cpus.as_deref(),
            reps: &reports,
        };
        let text = serde_json::to_string_pretty(&output).map_err(BenchError::Report)?;
        fs::write(path, text).map_err(BenchError::file(path))?;
    }
    let valid = reports.iter().all(|report| report.valid);
    if !valid {
        eprintln!("verification failed: the timing of this run is not valid");
    }
    Ok(valid)
}

fn millis(value: Option<f64>) -> String {
    value.map_or_else(|| "n/a".to_owned(), |ms| format!("{ms:.2} ms"))
}

fn build(root: &Path) -> Result<PathBuf, BenchError> {
    let output = Command::new("cargo")
        .args([
            "build",
            "--release",
            "-p",
            "mcrs",
            "--message-format=json-render-diagnostics",
        ])
        .env("CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER", "")
        .current_dir(root)
        .stderr(Stdio::inherit())
        .output()
        .map_err(|source| BenchError::Start {
            program: "cargo".to_owned(),
            source,
        })?;
    if !output.status.success() {
        return Err(BenchError::Build);
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<Artifact>(line).ok())
        .filter(|artifact| artifact.target.name == "mcrs")
        .find_map(|artifact| artifact.executable)
        .ok_or(BenchError::NoExecutable)
}

#[derive(Deserialize)]
struct Artifact {
    target: ArtifactTarget,
    executable: Option<PathBuf>,
}

#[derive(Deserialize)]
struct ArtifactTarget {
    name: String,
}

struct Server {
    child: Child,
    ticks: f64,
}

impl Server {
    fn send(&mut self, line: &str) -> Result<(), BenchError> {
        let stdin = self.child.stdin.as_mut().ok_or(BenchError::NoConsole)?;
        writeln!(stdin, "{line}")
            .and_then(|()| stdin.flush())
            .map_err(BenchError::Console)
    }

    fn sample(&self) -> Option<Sample> {
        probe::sample(self.child.id(), self.ticks)
    }

    fn cpu(&self) -> f64 {
        self.sample().map_or(0.0, |sample| sample.cpu_s)
    }

    fn quiesce(&self, timeout: Duration) -> bool {
        let end = Instant::now() + timeout;
        let mut last = self.cpu();
        while Instant::now() < end {
            std::thread::sleep(Duration::from_millis(1500));
            let now = self.cpu();
            if now - last < 0.05 {
                return true;
            }
            last = now;
        }
        false
    }

    fn exit_status(&mut self) -> Result<Option<ExitStatus>, BenchError> {
        self.child.try_wait().map_err(BenchError::Process)
    }

    fn stop(&mut self) -> Result<bool, BenchError> {
        match self.terminate() {
            Ok(Some(status)) => return Ok(status.success()),
            Ok(None) => {}
            Err(problem) => eprintln!("{problem}"),
        }
        self.child.kill().map_err(BenchError::Process)?;
        self.child.wait().map_err(BenchError::Process)?;
        Ok(false)
    }

    fn terminate(&mut self) -> Result<Option<ExitStatus>, BenchError> {
        if let Some(status) = self.exit_status()? {
            return Ok(Some(status));
        }
        let signalled = Command::new("kill")
            .args(["-TERM", &self.child.id().to_string()])
            .status()
            .map_err(|source| BenchError::Start {
                program: "kill".to_owned(),
                source,
            })?
            .success();
        let end = Instant::now() + Duration::from_secs(240);
        while signalled && Instant::now() < end {
            if let Some(status) = self.exit_status()? {
                return Ok(Some(status));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Ok(None)
    }
}

fn spawn(
    root: &Path,
    bin: &Path,
    options: &Options,
    dir: &Path,
    port: u16,
) -> Result<Server, BenchError> {
    fs::create_dir_all(dir.join("world")).map_err(BenchError::file(dir))?;
    let log_path = dir.join("server.log");
    let log = File::create(&log_path).map_err(BenchError::file(&log_path))?;
    let errors = log.try_clone().map_err(BenchError::file(&log_path))?;
    let mut command = match &options.cpus {
        Some(cpus) => {
            let mut command = Command::new("taskset");
            command.args(["-c", cpus]).arg(bin);
            command
        }
        None => Command::new(bin),
    };
    let child = command
        .arg("world")
        .current_dir(dir)
        .env("BEVY_ASSET_ROOT", root)
        .env("MINECRAFT_EULA", "true")
        .env("MCRS_PORT", port.to_string())
        .env("MCRS_ONLINE_MODE", "false")
        .env("MCRS_LAN_ANNOUNCE", "false")
        .env("MCRS_WORLD_SEED", SEED)
        .env("RUST_LOG", "column_supply=debug")
        .stdin(Stdio::piped())
        .stdout(log)
        .stderr(errors)
        .spawn()
        .map_err(|source| BenchError::Start {
            program: bin.display().to_string(),
            source,
        })?;
    Ok(Server {
        child,
        ticks: probe::clock_ticks(),
    })
}

fn wait_ready(server: &mut Server, port: u16) -> Result<(), BenchError> {
    let end = Instant::now() + Duration::from_secs(240);
    while Instant::now() < end {
        if let Some(status) = server.exit_status()? {
            return Err(BenchError::ExitedEarly(status));
        }
        if probe::status_ping(port) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err(BenchError::NoStatus)
}

struct Generation {
    seconds: f64,
    cpu_s: f64,
    timed_out: bool,
    peak_rss_kib: u64,
}

fn generate(server: &mut Server, radius: i32) -> Result<Generation, BenchError> {
    let base = server.cpu();
    let start = Instant::now();
    for [x1, z1, x2, z2] in square::slices(radius) {
        server.send(&format!("forceload add {x1} {z1} {x2} {z2}"))?;
    }
    let mut series = vec![(0.0, 0.0)];
    let mut anchor = 0;
    let mut peak_rss_kib = 0;
    loop {
        std::thread::sleep(POLL);
        let now = start.elapsed().as_secs_f64();
        if now > GENERATION_TIMEOUT || server.exit_status()?.is_some() {
            let (seconds, cpu_s) = series.last().copied().unwrap_or_default();
            return Ok(Generation {
                seconds,
                cpu_s,
                timed_out: true,
                peak_rss_kib,
            });
        }
        if let Some(sample) = server.sample() {
            peak_rss_kib = peak_rss_kib.max(sample.rss_kib);
            series.push((now, sample.cpu_s - base));
        }
        while series
            .get(anchor + 1)
            .is_some_and(|&(t, _)| t <= now - WINDOW)
        {
            anchor += 1;
        }
        let (t, cpu) = series.get(anchor).copied().unwrap_or_default();
        let last = series.last().map_or(0.0, |&(_, cpu)| cpu);
        if cpu > ACTIVITY_CPU_S && t <= now - WINDOW && last - cpu < QUIET_CPU_S {
            return Ok(Generation {
                seconds: t,
                cpu_s: cpu,
                timed_out: false,
                peak_rss_kib,
            });
        }
    }
}

fn percentile(log: &str, label: &str) -> Option<f64> {
    let rest = &log[log.rfind(label)? + label.len()..];
    let start = rest.find(|c: char| c.is_ascii_digit())?;
    let number: String = rest[start..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    number.parse().ok()
}

fn once(root: &Path, bin: &Path, options: &Options, rep: u32) -> Result<Report, BenchError> {
    let dir = std::env::temp_dir().join(format!("mcrs-genbench-{}-{rep}", std::process::id()));
    remove_dir(&dir)?;
    let port = mcrs_minecraft_dev_machine::free_port().map_err(BenchError::NoPort)?;
    let mut server = spawn(root, bin, options, &dir, port)?;
    let result = measure(&mut server, &dir, port, options.radius, rep);
    if result.is_err()
        && let Err(problem) = server.stop()
    {
        eprintln!("{problem}");
    }
    if result.as_ref().is_ok_and(|report| report.valid) {
        remove_dir(&dir)?;
    } else {
        eprintln!("kept {}", dir.display());
    }
    result
}

fn remove_dir(dir: &Path) -> Result<(), BenchError> {
    match fs::remove_dir_all(dir) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(BenchError::file(dir)(error)),
        _ => Ok(()),
    }
}

fn read_log(path: &Path) -> Result<String, BenchError> {
    fs::read_to_string(path).map_err(BenchError::file(path))
}

fn measure(
    server: &mut Server,
    dir: &Path,
    port: u16,
    radius: i32,
    rep: u32,
) -> Result<Report, BenchError> {
    server.send("whitelist on")?;
    wait_ready(server, port)?;
    let ready_quiet = server.quiesce(Duration::from_secs(120));
    server.send("tick freeze")?;
    std::thread::sleep(Duration::from_millis(500));
    let frozen_quiet = server.quiesce(Duration::from_secs(120));
    let startup_cpu_s = server.cpu();
    let pid = server.child.id();
    let faults_before = probe::faults(pid);
    let log_path = dir.join("server.log");
    let generation_start = read_log(&log_path)?.len();
    let generation = generate(server, radius)?;
    let faults_after = probe::faults(pid);
    let before = read_log(&log_path)?.len();
    server.send("tick query")?;
    std::thread::sleep(Duration::from_secs(1));
    let log = read_log(&log_path)?;
    let query = log.get(before..).unwrap_or_default();
    let supply = supply::parse(log.get(generation_start..before).unwrap_or_default());
    let peak_kib = probe::peak_rss_kib(pid)
        .unwrap_or(0)
        .max(generation.peak_rss_kib);
    let clean_stop = server.stop()?;
    let verification = region::verify(&dir.join("world"), radius)?;
    let columns = verification.expected;
    let columns_f = f64::from(columns);
    let fault_delta = match (faults_before, faults_after) {
        (Some(a), Some(b)) => Some(Faults {
            minor: b.minor.saturating_sub(a.minor),
            major: b.major.saturating_sub(a.major),
        }),
        _ => None,
    };
    Ok(Report {
        rep,
        radius,
        columns,
        seconds: generation.seconds,
        cpu_s: generation.cpu_s,
        columns_per_s: columns_f / generation.seconds,
        cpu_ms_per_column: generation.cpu_s * 1000.0 / columns_f,
        avg_busy_cores: generation.cpu_s / generation.seconds,
        peak_rss_mib: peak_kib as f64 / 1024.0,
        tick_query_p50_ms: percentile(query, "P50"),
        tick_query_p99_ms: percentile(query, "P99"),
        minor_faults_per_column: fault_delta.map(|f| f.minor as f64 / columns_f),
        major_faults: fault_delta.map(|f| f.major),
        startup_cpu_s,
        timed_out: generation.timed_out,
        clean_stop,
        valid: ready_quiet
            && frozen_quiet
            && verification.passed()
            && clean_stop
            && !generation.timed_out,
        verification,
        supply,
    })
}
