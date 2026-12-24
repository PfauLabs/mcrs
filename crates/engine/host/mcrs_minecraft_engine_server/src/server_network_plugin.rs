use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};

use bevy_app::{App, Plugin, SubApp, Update};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::world::World;
use mcrs_minecraft_engine_connection::InboundRateLimit;
use mcrs_minecraft_engine_connection::LoginMode;
use mcrs_minecraft_engine_connection::NetworkPlugin;
use mcrs_minecraft_engine_player_state::ClientInfoPlugin;
use mcrs_minecraft_engine_shared::OnlineMode;
use mcrs_minecraft_engine_world::{DimensionBuild, DimensionBuilders};
use mcrs_minecraft_nbt::NbtBudget;
use mcrs_minecraft_network_server::{DisconnectTexts, Upstream, default_favicon};
use mcrs_minecraft_protocol_translation::Selector;

use mcrs_minecraft_engine_login::configuration::{ConfigurationStatePlugin, KnownPackOffer};
use mcrs_minecraft_engine_login::login::{
    JoinLimits, LoginPlugin, LoginSettings, NetworkCompressionThreshold, ServicesKeysSource,
};
use mcrs_minecraft_engine_login::{ServerProfile, ShutdownPlugin, StatusPlugin};

use crate::dimension_worlds_plugin::DimensionWorldsPlugin;
use crate::require::require;
use crate::services_key_fetch::{ServicesKeysFetch, refresh_services_keys, services_keys_due};

pub struct ServerNetworkPlugin {
    pub bind_address: SocketAddr,
    pub announce_on_lan: bool,
    pub offer_known_packs: bool,
    pub compression_threshold: NetworkCompressionThreshold,
    pub join_limits: JoinLimits,
    pub motd: String,
    pub favicon: Option<String>,
    pub accepts_transfers: bool,
    pub hide_online_players: bool,
    pub enable_status: bool,
    pub rate_limit: InboundRateLimit,
    pub nbt_budget: NbtBudget,
    pub profile: ServerProfile,
    pub login_mode: LoginMode,
    pub login: LoginSettings,
    pub upstreams: Vec<Upstream>,
    pub disconnect: DisconnectTexts,
    pub selector: Selector,
}

impl ServerNetworkPlugin {
    pub fn embedded() -> Self {
        Self {
            bind_address: SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0).into(),
            compression_threshold: NetworkCompressionThreshold(-1),
            login_mode: LoginMode::Offline,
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
            join_limits: JoinLimits::default(),
            motd: "mcrs Server".to_owned(),
            favicon: Some(default_favicon()),
            accepts_transfers: false,
            hide_online_players: false,
            enable_status: true,
            rate_limit: InboundRateLimit::default(),
            nbt_budget: NbtBudget::default(),
            profile: ServerProfile::default(),
            login_mode: LoginMode::default(),
            login: LoginSettings::default(),
            upstreams: Vec::new(),
            disconnect: DisconnectTexts::default(),
            selector: Selector::default(),
        }
    }
}

impl Plugin for ServerNetworkPlugin {
    fn build(&self, app: &mut App) {
        require::<Self, DimensionWorldsPlugin>(app);
        app.insert_resource(KnownPackOffer(self.offer_known_packs));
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
            login_mode: self.login_mode.clone(),
            upstreams: self.upstreams.clone(),
            disconnect: self.disconnect.clone(),
            selector: self.selector,
        });
        app.insert_resource(self.compression_threshold);
        app.add_plugins(LoginPlugin {
            settings: self.login.clone(),
        });
        app.insert_resource(self.join_limits);
        app.add_plugins(ConfigurationStatePlugin);
        if !app.is_plugin_added::<ClientInfoPlugin>() {
            app.add_plugins(ClientInfoPlugin);
        }
        app.add_plugins(StatusPlugin);
        app.add_plugins(ShutdownPlugin);
        app.insert_resource(self.profile);
        app.world_mut()
            .get_resource_or_init::<DimensionBuilders>()
            .add(insert_online_mode);
        app.add_systems(Update, refresh_services_keys.run_if(services_keys_due));
    }

    fn finish(&self, app: &mut App) {
        if !matches!(app.world().get_resource(), Some(LoginMode::Online)) {
            return;
        }
        let Some(settings) = app.world().get_resource::<LoginSettings>() else {
            return;
        };
        if let Some(url) = settings.services_keys_url() {
            let fetch = ServicesKeysFetch::new(url.to_owned());
            app.insert_resource(fetch);
        } else if settings.services_keys != ServicesKeysSource::Off {
            tracing::warn!(
                "chat sessions are not checked: the session server is not the default one, and services_keys names no URL"
            );
        }
    }
}

fn insert_online_mode(host: &World, _: &DimensionBuild<'_>, sub_app: &mut SubApp) {
    if let Some(mode) = host.get_resource::<LoginMode>() {
        sub_app.insert_resource(OnlineMode(matches!(mode, LoginMode::Online)));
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
