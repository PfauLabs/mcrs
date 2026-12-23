use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::Duration;
use tokio::net::UdpSocket;
use tokio::sync::mpsc::Sender;
use tokio::task::JoinHandle;
use tokio::time::{MissedTickBehavior, interval};
use tracing::{info, warn};

pub(crate) const GROUP: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(224, 0, 2, 60), 4445);
pub(crate) const INTERVAL: Duration = Duration::from_millis(1500);

const MOTD_CLOSE: &str = "[/MOTD]";

fn announcement(motd: &str, port: u16) -> Option<String> {
    (!motd.contains(MOTD_CLOSE)).then(|| format!("[MOTD]{motd}{MOTD_CLOSE}[AD]{port}[/AD]"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unannounced {
    Off,
    Loopback,
    NoIpv4,
}

pub(crate) fn announce_port(bound: SocketAddr, enabled: bool) -> Result<u16, Unannounced> {
    let ip = bound.ip().to_canonical();
    if !enabled {
        Err(Unannounced::Off)
    } else if ip.is_loopback() {
        Err(Unannounced::Loopback)
    } else if !(ip.is_ipv4() || ip.is_unspecified()) {
        Err(Unannounced::NoIpv4)
    } else {
        Ok(bound.port())
    }
}

pub(crate) fn source_address(bound: SocketAddr) -> SocketAddr {
    match bound.ip().to_canonical() {
        IpAddr::V4(ip) => SocketAddr::new(ip.into(), 0),
        IpAddr::V6(_) => SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(), 0),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SendLog {
    Failed,
    Recovered,
}

fn after_send(failing: bool, sent: bool) -> (bool, Option<SendLog>) {
    let log = match (failing, sent) {
        (false, false) => Some(SendLog::Failed),
        (true, true) => Some(SendLog::Recovered),
        _ => None,
    };
    (!sent, log)
}

async fn announce(
    socket: UdpSocket,
    destination: SocketAddr,
    period: Duration,
    motd: String,
    port: u16,
    stopped: impl Future<Output = ()>,
) {
    let Some(datagram) = announcement(&motd, port) else {
        warn!(
            "LAN announcement not sent: the MOTD contains {MOTD_CLOSE}, so a vanilla client would drop it"
        );
        return;
    };
    let mut ticks = interval(period);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut stopped = std::pin::pin!(stopped);
    let mut failing = false;
    loop {
        tokio::select! {
            biased;
            () = &mut stopped => return,
            _ = ticks.tick() => {}
        }
        let sent = socket.send_to(datagram.as_bytes(), destination).await;
        let (next, log) = after_send(failing, sent.is_ok());
        failing = next;
        match (log, sent) {
            (Some(SendLog::Failed), Err(error)) => {
                warn!(
                    "LAN announcement to {destination} failed, retrying every {period:?}: {error}"
                );
            }
            (Some(SendLog::Recovered), _) => info!("LAN announcement to {destination} sends again"),
            _ => {}
        }
    }
}

pub(crate) fn start<T: Send + 'static>(
    source: SocketAddr,
    destination: SocketAddr,
    period: Duration,
    motd: String,
    port: u16,
    server: Sender<T>,
) -> std::io::Result<JoinHandle<()>> {
    let socket = std::net::UdpSocket::bind(source)?;
    socket.set_nonblocking(true)?;
    let socket = UdpSocket::from_std(socket)?;
    Ok(tokio::spawn(announce(
        socket,
        destination,
        period,
        motd,
        port,
        async move { server.closed().await },
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_datagram_is_the_reference_text_exactly() {
        assert_eq!(
            announcement("A Server", 25565).unwrap(),
            "[MOTD]A Server[/MOTD][AD]25565[/AD]"
        );
    }

    #[test]
    fn a_motd_that_closes_its_own_marker_is_refused() {
        assert_eq!(announcement("early[/MOTD]late", 25565), None);
    }

    fn addr(text: &str) -> SocketAddr {
        text.parse().unwrap()
    }

    #[test]
    fn a_network_listener_announces_its_bound_port_unless_the_setting_is_off() {
        for bound in [
            "0.0.0.0:25565",
            "192.168.1.20:25565",
            "[::]:25565",
            "[::ffff:192.168.1.20]:25565",
        ] {
            assert_eq!(announce_port(addr(bound), true), Ok(25565), "{bound}");
            assert_eq!(
                announce_port(addr(bound), false),
                Err(Unannounced::Off),
                "{bound}"
            );
        }
    }

    #[test]
    fn the_announcement_socket_binds_the_listeners_address() {
        assert_eq!(source_address(addr("0.0.0.0:25565")), addr("0.0.0.0:0"));
        assert_eq!(
            source_address(addr("192.168.1.20:25565")),
            addr("192.168.1.20:0")
        );
        assert_eq!(source_address(addr("[::]:25565")), addr("0.0.0.0:0"));
        assert_eq!(
            source_address(addr("[::ffff:192.168.1.20]:25565")),
            addr("192.168.1.20:0")
        );
    }

    use tokio::runtime::Runtime;
    use tokio::sync::mpsc;
    use tokio::time::timeout;

    const LIVENESS: Duration = Duration::from_secs(10);
    const FAST: Duration = Duration::from_millis(50);
    const SILENCE: Duration = Duration::from_millis(100);
    const PORT: u16 = 25565;
    const MOTD: &str = "mcrs Server! ;3";
    async fn loopback() -> UdpSocket {
        UdpSocket::bind("127.0.0.1:0").await.unwrap()
    }

    async fn receive(receiver: &UdpSocket) -> (Vec<u8>, SocketAddr) {
        let mut buffer = [0u8; 2048];
        let (len, from) = timeout(LIVENESS, receiver.recv_from(&mut buffer))
            .await
            .expect("a datagram within the liveness bound")
            .unwrap();
        (buffer[..len].to_vec(), from)
    }

    async fn drain(receiver: &UdpSocket) -> usize {
        let mut buffer = [0u8; 2048];
        let mut drained = 0;
        while timeout(SILENCE, receiver.recv_from(&mut buffer))
            .await
            .is_ok()
        {
            drained += 1;
        }
        drained
    }

    async fn assert_silent(receiver: &UdpSocket) {
        let mut buffer = [0u8; 2048];
        assert!(
            timeout(SILENCE, receiver.recv_from(&mut buffer))
                .await
                .is_err(),
            "a datagram arrived"
        );
    }

    fn expected() -> Vec<u8> {
        announcement(MOTD, PORT).unwrap().into_bytes()
    }

    #[test]
    fn the_started_announcement_sends_from_a_bound_socket_and_stops_with_its_channel() {
        Runtime::new().unwrap().block_on(async {
            let receiver = loopback().await;
            let (server, server_end) = mpsc::channel::<()>(1);
            let task = start(
                "127.0.0.1:0".parse().unwrap(),
                receiver.local_addr().unwrap(),
                FAST,
                MOTD.to_owned(),
                PORT,
                server,
            )
            .unwrap();
            for _ in 0..2 {
                let (datagram, from) = receive(&receiver).await;
                assert_eq!(datagram, expected());
                assert!(from.ip().is_loopback(), "{from}");
            }
            drop(server_end);
            timeout(LIVENESS, task)
                .await
                .expect("the task ends once the channel is closed")
                .expect("the task does not panic");
            drain(&receiver).await;
            assert_silent(&receiver).await;
        });
    }
}
