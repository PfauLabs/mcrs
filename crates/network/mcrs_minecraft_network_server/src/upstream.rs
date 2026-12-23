use mcrs_minecraft_network::FrameHook;
use std::net::IpAddr;

#[derive(Clone, Copy, Debug)]
pub struct Upstream {
    address: IpAddr,
    pub(crate) proxy_header: bool,
    pub(crate) frame_hook: Option<FrameHook>,
}

impl Upstream {
    #[must_use]
    pub fn new(address: IpAddr) -> Self {
        Self {
            address: address.to_canonical(),
            proxy_header: false,
            frame_hook: None,
        }
    }

    #[must_use]
    pub fn with_proxy_header(mut self) -> Self {
        self.proxy_header = true;
        self
    }

    #[must_use]
    pub fn with_frame_hook(mut self, hook: FrameHook) -> Self {
        self.frame_hook = Some(hook);
        self
    }

    pub(crate) fn of(peer: IpAddr, upstreams: &[Self]) -> Option<&Self> {
        let peer = peer.to_canonical();
        upstreams.iter().find(|upstream| upstream.address == peer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    #[test]
    fn pxp_cfg_001_a_peer_gets_the_first_entry_with_its_address() {
        let address = |last| Ipv4Addr::new(192, 0, 2, last);
        let upstreams = [2, 1, 1].map(|last| Upstream::new(address(last).into()));
        let cases = [
            (IpAddr::from(address(1)), Some(1)),
            (IpAddr::from(address(1).to_ipv6_mapped()), Some(1)),
            (IpAddr::from(address(2)), Some(0)),
            (IpAddr::from(address(3)), None),
        ];
        for (peer, entry) in cases {
            let found = Upstream::of(peer, &upstreams).and_then(|found| {
                upstreams
                    .iter()
                    .position(|entry| std::ptr::eq(entry, found))
            });
            assert_eq!(found, entry, "{peer}");
        }
    }
}
