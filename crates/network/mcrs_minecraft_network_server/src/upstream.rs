use mcrs_minecraft_network::FrameHook;
use std::net::IpAddr;

#[derive(Clone, Copy, Debug)]
pub struct Upstream {
    address: IpAddr,
    proxy_header: bool,
    frame_hook: Option<FrameHook>,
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
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct UpstreamRules {
    pub(crate) proxy_header: bool,
    pub(crate) frame_hook: Option<FrameHook>,
}

impl UpstreamRules {
    pub(crate) fn of(peer: IpAddr, upstreams: &[Upstream]) -> Self {
        let peer = peer.to_canonical();
        upstreams
            .iter()
            .filter(|upstream| upstream.address == peer)
            .fold(Self::default(), |rules, upstream| Self {
                proxy_header: rules.proxy_header || upstream.proxy_header,
                frame_hook: rules.frame_hook.or(upstream.frame_hook),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    #[test]
    fn pxp_cfg_001_a_peer_gets_the_rules_of_each_entry_with_its_address() {
        let proxy = IpAddr::from(Ipv4Addr::new(192, 0, 2, 1));
        let upstreams = [
            Upstream::new(proxy).with_proxy_header(),
            Upstream::new(proxy).with_frame_hook(|_, body| body.stream()),
        ];
        let mapped = IpAddr::from(Ipv4Addr::new(192, 0, 2, 1).to_ipv6_mapped());
        let direct = IpAddr::from(Ipv4Addr::new(192, 0, 2, 2));
        let rules = [proxy, mapped, direct].map(|peer| {
            let rules = UpstreamRules::of(peer, &upstreams);
            (rules.proxy_header, rules.frame_hook.is_some())
        });
        assert_eq!(rules, [(true, true), (true, true), (false, false)]);
    }
}
