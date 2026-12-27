use crate::accept_outcome::{AcceptOutcome, AcceptOutcomes, count};
use crate::intent::{IntentSettings, handle_intent};
use crate::proxy_header::read_proxy_header;
use crate::upstream::Upstream;
use mcrs_minecraft_network::packet_io::PacketIo;
use mcrs_minecraft_network::{FrameHook, Peer};
use mcrs_minecraft_numeric::kept_capacity;
use mcrs_minecraft_protocol::frame::TransformSelector;
use socket2::SockRef;
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};
use tokio::task::JoinSet;
use tokio::time::{sleep_until, timeout_at};
use tracing::{error, info, warn};

pub(crate) const SEND_BUFFER_BYTES: usize = 512 * 1024;
pub(crate) const ACCEPT_BACKLOG: i32 = 4096;
pub(crate) const HANDLE_CONNECTION_TIMEOUT: Duration = Duration::from_secs(5);
const ACCEPT_RETRY: Duration = Duration::from_secs(1);

pub const ACCEPT_BUCKET_CAP: u32 = 5;
pub const ACCEPT_REFILL_PER_SEC: f32 = 0.5;
pub const GLOBAL_HANDSHAKE_CAP: usize = 64;
const BUCKET_REFILL_PERIOD: Duration =
    Duration::from_secs((ACCEPT_BUCKET_CAP as f32 / ACCEPT_REFILL_PER_SEC) as u64);

pub struct TokenBucket {
    pub tokens: f32,
    last_refill: Instant,
}

impl TokenBucket {
    pub fn new(initial_tokens: u32) -> Self {
        Self {
            tokens: initial_tokens as f32,
            last_refill: Instant::now(),
        }
    }

    pub fn consume(&mut self, cap: u32, refill_per_sec: f32) -> bool {
        let elapsed = self.last_refill.elapsed().as_secs_f32();
        self.tokens = (self.tokens + elapsed * refill_per_sec).min(cap as f32);
        self.last_refill = Instant::now();
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }

    pub fn is_full(&self, cap: u32, refill_per_sec: f32) -> bool {
        self.tokens + self.last_refill.elapsed().as_secs_f32() * refill_per_sec >= cap as f32
    }
}

pub(crate) struct AcceptGate {
    per_ip: HashMap<IpAddr, TokenBucket>,
    last_sweep: Instant,
    handshakes: Arc<Semaphore>,
}

impl AcceptGate {
    pub(crate) fn new() -> Self {
        Self {
            per_ip: HashMap::new(),
            last_sweep: Instant::now(),
            handshakes: Arc::new(Semaphore::new(GLOBAL_HANDSHAKE_CAP)),
        }
    }

    pub(crate) async fn handshake_slot(&self) -> Option<OwnedSemaphorePermit> {
        self.handshakes.clone().acquire_owned().await.ok()
    }

    pub(crate) fn admit(&mut self, ip: IpAddr) -> bool {
        let ip = ip.to_canonical();
        if self.last_sweep.elapsed() >= BUCKET_REFILL_PERIOD {
            self.per_ip
                .retain(|_, bucket| !bucket.is_full(ACCEPT_BUCKET_CAP, ACCEPT_REFILL_PER_SEC));
            let kept = kept_capacity(self.per_ip.len(), self.per_ip.capacity());
            self.per_ip.shrink_to(kept);
            self.last_sweep = Instant::now();
        }
        if ip.is_loopback() {
            return true;
        }
        let bucket = self
            .per_ip
            .entry(ip)
            .or_insert_with(|| TokenBucket::new(ACCEPT_BUCKET_CAP));
        let admitted = bucket.consume(ACCEPT_BUCKET_CAP, ACCEPT_REFILL_PER_SEC);
        if !admitted {
            warn!(
                "accept-rate limit exceeded for {ip}; if it is a proxy, list its address as an upstream"
            );
        }
        admitted
    }
}

struct Arrival {
    socket: TcpStream,
    address: SocketAddr,
    upstream: Option<Upstream>,
    slot: OwnedSemaphorePermit,
    deadline: tokio::time::Instant,
}

type ProxyHeader = Result<Option<SocketAddr>, AcceptOutcome>;

pub(crate) async fn start_accept_loop<X: TransformSelector>(
    upstreams: Vec<Upstream>,
    intent: IntentSettings<X>,
    listener: TcpListener,
    outcomes: watch::Sender<AcceptOutcomes>,
) {
    match listener.local_addr() {
        Ok(address) => info!("Listening on {}", address),
        Err(e) => error!("Failed to read the listener address: {}", e),
    }

    let mut gate = AcceptGate::new();
    let mut headers: JoinSet<(Arrival, ProxyHeader)> = JoinSet::new();
    let mut accept_from = tokio::time::Instant::now();

    loop {
        let (arrival, client) = tokio::select! {
            accepted = next_arrival(&gate, &listener, &upstreams, accept_from) => match accepted {
                Some(Ok(arrival)) => {
                    let address = arrival.address;
                    let client = match arrival.upstream {
                        Some(upstream) if upstream.proxy_header => {
                            headers.spawn(read_client(arrival));
                            continue;
                        }
                        Some(_) => Ok(Peer::BehindProxy(address)),
                        None => charged_client(&mut gate, address),
                    };
                    (arrival, client)
                }
                Some(Err(e)) => {
                    error!("Failed to accept connection: {}", e);
                    count(&outcomes, AcceptOutcome::NotAccepted);
                    accept_from = tokio::time::Instant::now() + ACCEPT_RETRY;
                    continue;
                }
                None => return,
            },
            Some(read) = headers.join_next() => match read {
                Ok((arrival, header)) => {
                    let client = client_of(&mut gate, arrival.address, header, &upstreams);
                    (arrival, client)
                }
                Err(e) => {
                    error!("The read of a PROXY header stopped: {}", e);
                    count(&outcomes, AcceptOutcome::Failed);
                    continue;
                }
            },
        };
        match client {
            Ok(client) => {
                tokio::spawn(shake_hands(
                    intent.clone(),
                    arrival,
                    client,
                    outcomes.clone(),
                ));
            }
            Err(outcome) => count(&outcomes, outcome),
        }
    }
}

async fn next_arrival(
    gate: &AcceptGate,
    listener: &TcpListener,
    upstreams: &[Upstream],
    accept_from: tokio::time::Instant,
) -> Option<std::io::Result<Arrival>> {
    sleep_until(accept_from).await;
    let slot = gate.handshake_slot().await?;
    let accepted = listener.accept().await;
    Some(accepted.map(|(socket, address)| Arrival {
        socket,
        address,
        upstream: Upstream::of(address.ip(), upstreams).copied(),
        slot,
        deadline: tokio::time::Instant::now() + HANDLE_CONNECTION_TIMEOUT,
    }))
}

async fn read_client(mut arrival: Arrival) -> (Arrival, ProxyHeader) {
    let read = read_proxy_header(&mut arrival.socket);
    let header = match timeout_at(arrival.deadline, read).await {
        Ok(Ok(client)) => Ok(client),
        Ok(Err(e)) => {
            warn!("{} sent no valid PROXY header: {e}", arrival.address);
            Err(AcceptOutcome::BadProxyHeader)
        }
        Err(e) => {
            warn!("{} sent no PROXY header in time: {e}", arrival.address);
            Err(AcceptOutcome::TimedOut)
        }
    };
    (arrival, header)
}

fn client_of(
    gate: &mut AcceptGate,
    proxy: SocketAddr,
    header: ProxyHeader,
    upstreams: &[Upstream],
) -> Result<Peer, AcceptOutcome> {
    match header? {
        None => Ok(Peer::BehindProxy(proxy)),
        Some(client) if Upstream::is_proxy(client.ip(), upstreams) => Ok(Peer::Known(client)),
        Some(client) => charged_client(gate, client),
    }
}

fn charged_client(gate: &mut AcceptGate, client: SocketAddr) -> Result<Peer, AcceptOutcome> {
    if !gate.admit(client.ip()) {
        return Err(AcceptOutcome::RateLimited);
    }
    Ok(Peer::Known(client))
}

async fn shake_hands<X: TransformSelector>(
    intent: IntentSettings<X>,
    arrival: Arrival,
    client: Peer,
    outcomes: watch::Sender<AcceptOutcomes>,
) {
    let Arrival {
        socket,
        address,
        upstream,
        slot,
        deadline,
    } = arrival;
    let hook = upstream.and_then(|upstream| upstream.frame_hook);
    let outcome = timeout_at(deadline, handle_connection(intent, socket, client, hook))
        .await
        .unwrap_or_else(|e| {
            warn!("{} Failed to handle connection: {}", address, e);
            AcceptOutcome::TimedOut
        });
    count(&outcomes, outcome);
    drop(slot);
}

async fn handle_connection<X: TransformSelector>(
    intent: IntentSettings<X>,
    stream: TcpStream,
    peer: Peer,
    frame_hook: Option<FrameHook>,
) -> AcceptOutcome {
    let remote_addr = peer.nearest_addr();
    if let Err(e) = stream.set_nodelay(true) {
        warn!("Failed to set nodelay on {}: {}", remote_addr, e);
    }
    if let Err(e) = SockRef::from(&stream).set_send_buffer_size(SEND_BUFFER_BYTES) {
        warn!("Failed to set the send buffer on {}: {}", remote_addr, e);
    }
    let io = PacketIo::new(stream);
    match handle_intent(intent, io, peer, frame_hook).await {
        Ok(outcome) => outcome,
        Err(e) => {
            warn!("Error during handshake with {}: {}", remote_addr, e);
            AcceptOutcome::Failed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    #[test]
    fn buckets_full_again_are_dropped_after_a_refill_period() {
        let mut gate = AcceptGate::new();
        for i in 0..100 {
            gate.admit(IpAddr::V4(Ipv4Addr::new(10, 0, 0, i)));
        }
        assert_eq!(gate.per_ip.len(), 100);

        let earlier = Instant::now() - BUCKET_REFILL_PERIOD;
        let drained = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 0));
        gate.last_sweep = earlier;
        for bucket in gate.per_ip.values_mut() {
            bucket.last_refill = earlier;
        }
        let bucket = gate.per_ip.get_mut(&drained).unwrap();
        bucket.tokens = 0.0;
        bucket.last_refill = Instant::now();

        gate.admit(IpAddr::V4(Ipv4Addr::new(10, 0, 1, 0)));
        let mut kept: Vec<_> = gate.per_ip.keys().copied().collect();
        kept.sort();
        assert_eq!(kept, [drained, IpAddr::V4(Ipv4Addr::new(10, 0, 1, 0))]);
    }

    #[test]
    fn pxp_use_002_the_header_address_is_charged_and_the_upstream_is_not() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let client = |header: &[u8], gate: &mut AcceptGate, upstreams: &[Upstream]| {
            let upstream = "198.51.100.1:40000".parse().unwrap();
            let header = runtime
                .block_on(read_proxy_header(&mut &header[..]))
                .unwrap();
            client_of(gate, upstream, Ok(header), upstreams)
        };
        let header =
            |source: &str| format!("PROXY TCP4 {source} 192.0.2.10 51234 25565\r\n").into_bytes();
        let load_balancer = Upstream::any().with_proxy_header();
        let mut gate = AcceptGate::new();
        let drained: IpAddr = "203.0.113.7".parse().unwrap();
        gate.per_ip.insert(
            drained,
            TokenBucket {
                tokens: 0.0,
                last_refill: Instant::now() + Duration::from_secs(3600),
            },
        );

        assert_eq!(
            client(&header("203.0.113.7"), &mut gate, &[load_balancer]),
            Err(AcceptOutcome::RateLimited)
        );
        assert_eq!(
            client(
                &header("203.0.113.7"),
                &mut gate,
                &[load_balancer, Upstream::new(drained)]
            ),
            Ok(Peer::Known("203.0.113.7:51234".parse().unwrap()))
        );
        let exact_balancer = Upstream::new([198, 51, 100, 1].into()).with_proxy_header();
        assert_eq!(
            client(
                &header("203.0.113.7"),
                &mut gate,
                &[exact_balancer, Upstream::any()]
            ),
            Ok(Peer::Known("203.0.113.7:51234".parse().unwrap()))
        );
        assert_eq!(
            client(&header("203.0.113.8"), &mut gate, &[load_balancer]),
            Ok(Peer::Known("203.0.113.8:51234".parse().unwrap()))
        );
        assert_eq!(
            client(
                b"\r\n\r\n\0\r\nQUIT\n\x20\x00\x00\x00",
                &mut gate,
                &[load_balancer]
            ),
            Ok(Peer::BehindProxy("198.51.100.1:40000".parse().unwrap()))
        );
        let mut charged: Vec<_> = gate.per_ip.keys().copied().collect();
        charged.sort();
        assert_eq!(charged, [drained, "203.0.113.8".parse::<IpAddr>().unwrap()]);
    }

    #[test]
    fn pxp_use_002_a_mapped_loopback_address_is_not_charged() {
        let mut gate = AcceptGate::new();
        assert!(gate.admit(Ipv4Addr::LOCALHOST.to_ipv6_mapped().into()));
        assert!(gate.per_ip.is_empty());
    }

    #[test]
    fn retries_faster_than_one_token_still_refill_the_bucket() {
        let mut bucket = TokenBucket::new(0);
        bucket.last_refill = Instant::now() - Duration::from_secs(1);
        assert!(!bucket.consume(ACCEPT_BUCKET_CAP, ACCEPT_REFILL_PER_SEC));
        bucket.last_refill = Instant::now() - Duration::from_secs(1);
        assert!(bucket.consume(ACCEPT_BUCKET_CAP, ACCEPT_REFILL_PER_SEC));
    }
}
