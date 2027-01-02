use std::io;
use std::net::Ipv4Addr;
use std::net::TcpListener;
use std::net::UdpSocket;

const MAX_REFUSED_PORTS: u32 = 2000;

pub fn free_port() -> io::Result<u16> {
    let mut refused = 0;
    loop {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        match UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)) {
            Ok(_) => return Ok(port),
            Err(error) if refused == MAX_REFUSED_PORTS => return Err(error),
            Err(_) => refused += 1,
        }
    }
}
