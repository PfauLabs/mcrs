use std::io;
use std::net::SocketAddr;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use mcrs_metrics::Page;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::Runtime;
use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

use crate::process_metrics;

const MAX_REQUEST_BYTES: usize = 8 * 1024;
const MAX_REQUESTS_AT_ONCE: usize = 16;
const ANSWER_TIMEOUT: Duration = Duration::from_secs(5);
const ACCEPT_RETRY: Duration = Duration::from_secs(1);

struct Snapshot {
    text: String,
    taken: Instant,
}

pub(crate) fn start(
    address: SocketAddr,
    published: watch::Receiver<String>,
) -> io::Result<SocketAddr> {
    let listener = std::net::TcpListener::bind(address)?;
    listener.set_nonblocking(true)?;
    let bound = listener.local_addr()?;
    let (started, outcome) = mpsc::channel();
    std::thread::Builder::new()
        .name("metrics".to_owned())
        .spawn(move || match endpoint_runtime(listener) {
            Ok((runtime, listener)) => {
                let _ = started.send(Ok(bound));
                runtime.block_on(serve(listener, published));
            }
            Err(error) => {
                let _ = started.send(Err(error));
            }
        })?;
    outcome.recv().map_err(io::Error::other)?
}

fn endpoint_runtime(listener: std::net::TcpListener) -> io::Result<(Runtime, TcpListener)> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let listener = {
        let _guard = runtime.enter();
        TcpListener::from_std(listener)?
    };
    Ok((runtime, listener))
}

async fn serve(listener: TcpListener, mut published: watch::Receiver<String>) {
    let snapshots = watch::Sender::new(Snapshot {
        text: String::new(),
        taken: Instant::now(),
    });
    let mut answers = JoinSet::new();
    loop {
        tokio::select! {
            accepted = listener.accept(), if answers.len() < MAX_REQUESTS_AT_ONCE => match accepted {
                Ok((stream, _)) => {
                    answers.spawn(timeout(ANSWER_TIMEOUT, answer(stream, snapshots.subscribe())));
                }
                Err(error) => {
                    tracing::warn!("a metrics request was not accepted: {error}");
                    sleep(ACCEPT_RETRY).await;
                }
            },
            Some(answered) = answers.join_next() => match answered {
                Ok(Ok(Ok(()))) => {}
                Ok(Ok(Err(error))) => tracing::debug!("a metrics request failed: {error}"),
                Ok(Err(_)) => tracing::debug!("a metrics request took too long"),
                Err(error) => tracing::warn!("a metrics answer stopped: {error}"),
            },
            changed = published.changed() => {
                if changed.is_err() {
                    return;
                }
                snapshots.send_modify(|snapshot| {
                    snapshot.text.clone_from(&published.borrow_and_update());
                    snapshot.taken = Instant::now();
                });
            }
        }
    }
}

async fn answer(mut stream: TcpStream, snapshots: watch::Receiver<Snapshot>) -> io::Result<()> {
    let mut request = Vec::new();
    while !request.windows(4).any(|end| end == b"\r\n\r\n") {
        if request.len() >= MAX_REQUEST_BYTES {
            return respond(&mut stream, "431 Request Header Fields Too Large", &[]).await;
        }
        if stream.read_buf(&mut request).await? == 0 {
            return Ok(());
        }
    }
    let line = request.split(|&byte| byte == b'\r').next();
    let mut words = line.unwrap_or_default().split(|&byte| byte == b' ');
    let (method, target) = (words.next(), words.next().unwrap_or_default());
    if method != Some(b"GET") {
        return respond(&mut stream, "405 Method Not Allowed", &[]).await;
    }
    if target.split(|&byte| byte == b'?').next() != Some(b"/metrics") {
        return respond(&mut stream, "404 Not Found", &[]).await;
    }
    let mut page = Page::default();
    if cfg!(target_os = "linux")
        && let Err(error) = process_metrics::write(&mut page).await
    {
        tracing::debug!("the process metrics were not read: {error}");
    }
    let (server, taken) = {
        let snapshot = snapshots.borrow();
        (snapshot.text.clone(), snapshot.taken)
    };
    page.gauge(
        "mcrs_snapshot_age_seconds",
        "Time since the server loop filled this page, or since the start before the first page. It grows when the loop hangs.",
    )
    .value(taken.elapsed().as_secs_f64());
    let mut process = String::new();
    page.finish_into(&mut process);
    respond(
        &mut stream,
        "200 OK",
        &[process.as_bytes(), server.as_bytes()],
    )
    .await
}

async fn respond(stream: &mut TcpStream, status: &str, body: &[&[u8]]) -> io::Result<()> {
    let length: usize = body.iter().map(|part| part.len()).sum();
    let head = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: text/plain; version=0.0.4; charset=utf-8\r\n\
         Content-Length: {length}\r\n\
         Connection: close\r\n\r\n"
    );
    stream.write_all(head.as_bytes()).await?;
    for part in body {
        stream.write_all(part).await?;
    }
    stream.shutdown().await
}
