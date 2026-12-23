use mcrs_minecraft_network::FrameHook;
use std::net::IpAddr;

#[derive(Clone, Copy, Debug)]
pub struct Upstream {
    address: Option<IpAddr>,
    pub(crate) proxy_header: bool,
    pub(crate) frame_hook: Option<FrameHook>,
}

impl Upstream {
    #[must_use]
    pub fn new(address: IpAddr) -> Self {
        Self {
            address: Some(address.to_canonical()),
            ..Self::any()
        }
    }

    #[must_use]
    pub fn any() -> Self {
        Self {
            address: None,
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

    pub(crate) fn is_proxy(client: IpAddr, upstreams: &[Self]) -> bool {
        Self::of(client, upstreams)
            .is_some_and(|entry| entry.address.is_some() || !entry.proxy_header)
    }

    pub(crate) fn of(peer: IpAddr, upstreams: &[Self]) -> Option<&Self> {
        let peer = peer.to_canonical();
        let entry = |address| upstreams.iter().find(|entry| entry.address == address);
        entry(Some(peer)).or_else(|| entry(None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    #[test]
    fn pxp_cfg_001_an_exact_address_wins_over_any_address() {
        let address = |last| Ipv4Addr::new(192, 0, 2, last);
        let upstreams = [2, 1, 1].map(|last| Upstream::new(address(last).into()));
        let [other, first, repeated] = upstreams;
        let with_any = [Upstream::any(), other, first, repeated];
        let position = |peer, upstreams: &[Upstream]| {
            let found = Upstream::of(peer, upstreams)?;
            upstreams
                .iter()
                .position(|entry| std::ptr::eq(entry, found))
        };
        let cases = [
            (IpAddr::from(address(1)), Some(1), Some(2)),
            (IpAddr::from(address(1).to_ipv6_mapped()), Some(1), Some(2)),
            (IpAddr::from(address(2)), Some(0), Some(1)),
            (IpAddr::from(address(3)), None, Some(0)),
        ];
        for (peer, listed, or_any) in cases {
            assert_eq!(position(peer, &upstreams), listed, "{peer}");
            assert_eq!(position(peer, &with_any), or_any, "{peer} with any");
        }
    }
}
