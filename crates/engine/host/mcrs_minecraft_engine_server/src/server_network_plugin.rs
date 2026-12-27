use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::num::NonZeroUsize;

use bevy_app::{App, Plugin, SubApp};
use mcrs_minecraft_engine_connection::InboundRateLimit;
use mcrs_minecraft_engine_connection::LoginMode;
use mcrs_minecraft_engine_connection::NetworkPlugin;
use mcrs_minecraft_engine_player_state::ClientInfoPlugin;
use mcrs_minecraft_engine_shared::OnlineMode;
use mcrs_minecraft_engine_world::{DimensionBuild, DimensionBuilders, DimensionSeed, NotInSeed};
use mcrs_minecraft_item_registries::registry_names::SetForm;
use mcrs_minecraft_nbt::NbtBudget;
use mcrs_minecraft_network_readers::ReadMode;
use mcrs_minecraft_network_server::{DisconnectTexts, Upstream, default_favicon};
use mcrs_minecraft_protocol::{CompressionThreshold, PackedForm};
use mcrs_minecraft_protocol_translation::{Selector, UpdateTags};

use mcrs_minecraft_engine_login::configuration::{ConfigurationStatePlugin, KnownPackOffer};
use mcrs_minecraft_engine_login::login::{
    JoinLimits, LoginPlugin, LoginSettings, NetworkCompressionThreshold,
};
use mcrs_minecraft_engine_login::{ServerProfile, ShutdownPlugin, StatusPlugin};

use crate::dimension_worlds_plugin::DimensionWorldsPlugin;
use crate::require::require;
use crate::services_key_fetch::ServicesKeysPlugin;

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
    pub update_tags: UpdateTags,
    pub worker_threads: Option<NonZeroUsize>,
    pub read_mode: ReadMode,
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
            update_tags: UpdateTags::default(),
            worker_threads: None,
            read_mode: ReadMode::default(),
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
            selector: self.selector.clone().with_client_core_pack(),
            worker_threads: self.worker_threads,
            read_mode: self.read_mode,
        });
        app.insert_resource(self.compression_threshold);
        app.insert_resource(
            if CompressionThreshold(self.compression_threshold.0).is_on() {
                PackedForm::Frame
            } else {
                PackedForm::Packet
            },
        );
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
        app.insert_resource(match self.update_tags {
            UpdateTags::Full => SetForm::Names,
            UpdateTags::Short { .. } => SetForm::Members,
        });
        app.insert_resource(self.update_tags.clone());
        let mut builders = app.world_mut().get_resource_or_init::<DimensionBuilders>();
        builders.seed::<LoginMode>();
        builders.add(insert_online_mode);
        builders.share::<SetForm>();
        builders.share::<PackedForm>();
        app.add_plugins(ServicesKeysPlugin);
    }
}

fn insert_online_mode(
    seed: &DimensionSeed,
    _: &DimensionBuild<'_>,
    sub_app: &mut SubApp,
) -> Result<(), NotInSeed> {
    if let Some(mode) = seed.get::<LoginMode>()? {
        sub_app.insert_resource(OnlineMode(matches!(mode, LoginMode::Online)));
    }
    Ok(())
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
