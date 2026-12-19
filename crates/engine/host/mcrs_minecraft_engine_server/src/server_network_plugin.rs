use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};

use bevy_app::{App, AppExit, Plugin};
use mcrs_minecraft_engine_connection::InboundRateLimit;
use mcrs_minecraft_engine_connection::NetworkPlugin;
use mcrs_minecraft_engine_player_state::ClientInfoPlugin;
use mcrs_minecraft_nbt::NbtBudget;
use mcrs_minecraft_network_server::{DisconnectTexts, ForwardingSecret, default_favicon};
use mcrs_minecraft_protocol_translation::Selector;

use mcrs_minecraft_engine_login::configuration::{ConfigurationStatePlugin, KnownPackOffer};
use mcrs_minecraft_engine_login::login::{
    JoinLimits, LoginPlugin, LoginSettings, NetworkCompressionThreshold, ProxyForwarding,
    SingleplayerProfile,
};
use mcrs_minecraft_engine_login::{KeepAlivePlugin, ServerProfile, ShutdownPlugin, StatusPlugin};

use crate::dimension_worlds_plugin::DimensionWorldsPlugin;
use crate::require::require;

pub struct ServerNetworkPlugin {
    pub bind_address: SocketAddr,
    pub announce_on_lan: bool,
    pub offer_known_packs: bool,
    pub compression_threshold: NetworkCompressionThreshold,
    pub singleplayer_profile: Option<SingleplayerProfile>,
    pub join_limits: JoinLimits,
    pub motd: String,
    pub favicon: Option<String>,
    pub accepts_transfers: bool,
    pub hide_online_players: bool,
    pub enable_status: bool,
    pub rate_limit: InboundRateLimit,
    pub nbt_budget: NbtBudget,
    pub profile: ServerProfile,
    pub login: LoginSettings,
    pub forwarding: Option<ForwardingSecret>,
    pub proxy_upstreams: Vec<IpAddr>,
    pub disconnect: DisconnectTexts,
    pub selector: Selector,
}

impl ServerNetworkPlugin {
    pub fn embedded() -> Self {
        Self {
            bind_address: SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0).into(),
            compression_threshold: NetworkCompressionThreshold(-1),
            login: LoginSettings {
                online_mode: false,
                ..LoginSettings::default()
            },
            ..Default::default()
        }
    }
}

impl Default for ServerNetworkPlugin {
    fn default() -> Self {
        Self {
            bind_address: SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 25565).into(),
            announce_on_lan: true,
            offer_known_packs: true,
            compression_threshold: NetworkCompressionThreshold::default(),
            singleplayer_profile: None,
            join_limits: JoinLimits::default(),
            motd: "mcrs Server".to_owned(),
            favicon: Some(default_favicon()),
            accepts_transfers: false,
            hide_online_players: false,
            enable_status: true,
            rate_limit: InboundRateLimit::default(),
            nbt_budget: NbtBudget::default(),
            profile: ServerProfile::default(),
            login: LoginSettings::default(),
            forwarding: None,
            proxy_upstreams: Vec::new(),
            disconnect: DisconnectTexts::default(),
            selector: Selector::default(),
        }
    }
}

impl Plugin for ServerNetworkPlugin {
    fn build(&self, app: &mut App) {
        require::<Self, DimensionWorldsPlugin>(app);
        if let Err(error) = self.login.check_forwarding(self.forwarding.is_some()) {
            tracing::error!("{error}");
            app.world_mut().write_message(AppExit::from_code(2));
            return;
        }
        app.insert_resource(KnownPackOffer(self.offer_known_packs));
        if let Some(host) = &self.singleplayer_profile {
            app.insert_resource(host.clone());
        }
        app.add_plugins(NetworkPlugin {
            address: self.bind_address,
            announce_on_lan: self.announce_on_lan,
            max_players: self.join_limits.max_players,
            motd: self.motd.clone(),
            favicon: self.favicon.clone(),
            accepts_transfers: self.accepts_transfers,
            hide_online_players: self.hide_online_players,
            enable_status: self.enable_status,
            rate_limit: self.rate_limit,
            nbt_budget: self.nbt_budget,
            per_ip_accept_limit: self.forwarding.is_none(),
            proxy_upstreams: self.proxy_upstreams.clone(),
            disconnect: self.disconnect.clone(),
            selector: self.selector,
        });
        app.insert_resource(self.compression_threshold);
        app.add_plugins(LoginPlugin {
            settings: self.login.clone(),
        });
        app.insert_resource(self.join_limits);
        app.add_plugins(ConfigurationStatePlugin);
        app.add_plugins(KeepAlivePlugin);
        if !app.is_plugin_added::<ClientInfoPlugin>() {
            app.add_plugins(ClientInfoPlugin);
        }
        app.add_plugins(StatusPlugin);
        app.add_plugins(ShutdownPlugin);
        app.insert_resource(self.profile);
        if let Some(secret) = &self.forwarding {
            app.insert_resource(ProxyForwarding(secret.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loop_cfg_001_the_default_and_embedded_plugins_have_the_public_profile() {
        assert_eq!(
            ServerNetworkPlugin::default().profile,
            ServerProfile::Public
        );
        assert_eq!(
            ServerNetworkPlugin::embedded().profile,
            ServerProfile::Public
        );
    }
}
