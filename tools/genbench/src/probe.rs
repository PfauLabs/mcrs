use std::fs;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::process::Command;
use std::time::Duration;

#[derive(Clone, Copy)]
pub struct Sample {
    pub cpu_s: f64,
    pub rss_kib: u64,
}

#[derive(Default, Clone, Copy)]
pub struct Faults {
    pub minor: u64,
    pub major: u64,
}

pub fn clock_ticks() -> f64 {
    Command::new("getconf")
        .arg("CLK_TCK")
        .output()
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(100.0)
}

struct ProcStat {
    faults: Faults,
    cpu_ticks: u64,
}

fn proc_stat(pid: u32) -> Option<ProcStat> {
    let text = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let (_, after) = text.rsplit_once(')')?;
    let fields: Vec<&str> = after.split_whitespace().collect();
    let number = |index: usize| fields.get(index)?.parse::<u64>().ok();
    Some(ProcStat {
        faults: Faults {
            minor: number(7)?,
            major: number(9)?,
        },
        cpu_ticks: number(11)? + number(12)?,
    })
}

pub fn sample(pid: u32, ticks: f64) -> Option<Sample> {
    if cfg!(target_os = "linux") {
        let stat = proc_stat(pid)?;
        return Some(Sample {
            cpu_s: stat.cpu_ticks as f64 / ticks,
            rss_kib: 0,
        });
    }
    let out = Command::new("ps")
        .args(["-o", "cputime=,rss=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let mut parts = text.split_whitespace();
    let cpu_s = parts.next()?.split(':').try_fold(0.0, |acc, part| {
        Some(acc * 60.0 + part.parse::<f64>().ok()?)
    })?;
    let rss_kib = parts.next()?.parse().ok()?;
    Some(Sample { cpu_s, rss_kib })
}

pub fn faults(pid: u32) -> Option<Faults> {
    proc_stat(pid).map(|stat| stat.faults)
}

pub fn peak_rss_kib(pid: u32) -> Option<u64> {
    let text = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let line = text.lines().find(|line| line.starts_with("VmHWM"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

fn varint(mut value: u32, out: &mut Vec<u8>) {
    loop {
        let byte = (value & 0x7F) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn frame(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    varint(payload.len() as u32, &mut out);
    out.extend_from_slice(payload);
    out
}

pub fn status_ping(port: u16) -> bool {
    let timeout = Duration::from_millis(500);
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let Ok(mut stream) = TcpStream::connect_timeout(&address, timeout) else {
        return false;
    };
    let mut handshake = Vec::new();
    varint(0, &mut handshake);
    varint(778, &mut handshake);
    varint(9, &mut handshake);
    handshake.extend_from_slice(b"127.0.0.1");
    handshake.extend_from_slice(&port.to_be_bytes());
    varint(1, &mut handshake);
    let mut request = frame(&handshake);
    request.extend_from_slice(&frame(&[0]));
    if stream.set_read_timeout(Some(timeout)).is_err() || stream.write_all(&request).is_err() {
        return false;
    }
    let mut reply = [0u8; 64];
    stream.read(&mut reply).is_ok_and(|n| n > 4)
}

pub fn free_port() -> io::Result<u16> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    Ok(listener.local_addr()?.port())
}
