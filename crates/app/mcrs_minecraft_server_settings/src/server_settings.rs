use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use core::net::{IpAddr, SocketAddr};
use core::num::{NonZeroU32, NonZeroUsize};

use mcrs_minecraft_core::{Difficulty, MaxViewDistance};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_resource::ResourceLocationBuf;

use crate::limit_setting::{LimitSetting, RateSetting};
use crate::reader::{Reader, flag};
use crate::setting_error::SettingError;
use crate::world_settings::WorldSettings;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoginModeSetting {
    Online,
    Offline,
    Velocity(Secret),
    BungeeCord(Vec<Secret>),
    BungeeCordUnverified,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ForwardingProxies {
    Listed(Vec<IpAddr>),
    Any,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReadModeSetting {
    #[default]
    Auto,
    IoUring,
    Epoll,
    Tokio,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DimensionExecutorSetting {
    #[default]
    Single,
    Multi,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret(pub String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

impl ReadModeSetting {
    fn read_from<L: Fn(&str) -> Option<String>, R: FnMut(SettingError)>(
        reader: &mut Reader<'_, L, R>,
    ) -> Self {
        reader
            .read_or_stop(
                "NETWORK_READ_MODE",
                "auto, io_uring, epoll or tokio",
                |raw| match raw.to_ascii_lowercase().as_str() {
                    "auto" => Some(Self::Auto),
                    "io_uring" => Some(Self::IoUring),
                    "epoll" => Some(Self::Epoll),
                    "tokio" => Some(Self::Tokio),
                    _ => None,
                },
            )
            .unwrap_or_default()
    }
}

impl DimensionExecutorSetting {
    fn read_from<L: Fn(&str) -> Option<String>, R: FnMut(SettingError)>(
        reader: &mut Reader<'_, L, R>,
    ) -> Self {
        reader
            .read_or_stop("DIMENSION_EXECUTOR", "single or multi", |raw| {
                match raw.to_ascii_lowercase().as_str() {
                    "single" => Some(Self::Single),
                    "multi" => Some(Self::Multi),
                    _ => None,
                }
            })
            .unwrap_or_default()
    }
}

impl LoginModeSetting {
    fn read_from<L: Fn(&str) -> Option<String>, R: FnMut(SettingError)>(
        reader: &mut Reader<'_, L, R>,
        default: &Self,
        proxies: &ForwardingProxies,
    ) -> Option<Self> {
        let online = reader.flag("ONLINE_MODE", *default == Self::Online);
        let secret = Secret((reader.lookup)("FORWARDING_SECRET").unwrap_or_default());
        let tokens = (reader.lookup)("FORWARDING_TOKENS").map_or_else(Vec::new, |raw| tokens(&raw));
        let forwarding = if (reader.lookup)("FORWARDING").is_some() {
            reader.read_or_stop(
                "FORWARDING",
                "off, velocity, bungeecord or bungeecord-unverified",
                forwarding_mode,
            )?
        } else {
            ForwardingMode::Off
        };
        let conflicts = [
            (
                forwarding != ForwardingMode::Velocity && !secret.0.is_empty(),
                "FORWARDING_SECRET",
                "is set, but only MCRS_FORWARDING=velocity uses it",
            ),
            (
                forwarding != ForwardingMode::BungeeCord && !tokens.is_empty(),
                "FORWARDING_TOKENS",
                "is set, but only MCRS_FORWARDING=bungeecord uses it",
            ),
            (
                forwarding == ForwardingMode::Off
                    && *proxies != ForwardingProxies::Listed(Vec::new()),
                "FORWARDING_PROXIES",
                "is set, but MCRS_FORWARDING is off",
            ),
            (
                forwarding != ForwardingMode::Off && online,
                "ONLINE_MODE",
                "is on, but proxy forwarding needs MCRS_ONLINE_MODE=off",
            ),
        ];
        for (_, name, conflict) in conflicts.into_iter().filter(|(found, ..)| *found) {
            reader.conflict(name, conflict);
        }
        Some(match forwarding {
            ForwardingMode::Off if online => Self::Online,
            ForwardingMode::Off => Self::Offline,
            ForwardingMode::Velocity => Self::Velocity(secret),
            ForwardingMode::BungeeCord => Self::BungeeCord(tokens),
            ForwardingMode::BungeeCordUnverified => Self::BungeeCordUnverified,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct ServerSettings {
    pub bind_address: Option<IpAddr>,
    pub port: Option<u16>,
    pub compute_threads: Option<NonZeroUsize>,
    pub dimension_executor: DimensionExecutorSetting,
    pub network_read_mode: ReadModeSetting,
    pub default_game_mode: Option<GameMode>,
    pub difficulty: Difficulty,
    pub mob_ai: bool,
    pub debug_views: bool,
    pub lan_announce: bool,
    pub compression_threshold: Option<i32>,
    pub accept_transfers: bool,
    pub enable_status: bool,
    pub hide_online_players: bool,
    pub white_list: bool,
    pub enforce_whitelist: bool,
    pub max_players: Option<u32>,
    pub max_players_per_ip: Option<LimitSetting<NonZeroU32>>,
    pub join_rate: Option<LimitSetting<RateSetting>>,
    pub login_mode: LoginModeSetting,
    pub forwarding_proxies: ForwardingProxies,
    pub prevent_proxy_connections: bool,
    pub key_rotation_period_seconds: u32,
    pub proxy_upstreams: Vec<IpAddr>,
    pub world: WorldSettings,
    pub max_view_distance: MaxViewDistance,
    pub metrics_address: Option<SocketAddr>,
    pub keep_spawn_loaded: bool,
    pub short_update_tags: Option<Vec<ResourceLocationBuf>>,
}

impl Default for ServerSettings {
    fn default() -> Self {
        Self {
            bind_address: None,
            port: None,
            compute_threads: None,
            dimension_executor: DimensionExecutorSetting::default(),
            network_read_mode: ReadModeSetting::default(),
            default_game_mode: None,
            difficulty: Difficulty::Easy,
            mob_ai: true,
            debug_views: false,
            lan_announce: true,
            compression_threshold: None,
            accept_transfers: false,
            enable_status: true,
            hide_online_players: false,
            white_list: false,
            enforce_whitelist: false,
            max_players: None,
            max_players_per_ip: None,
            join_rate: None,
            login_mode: LoginModeSetting::Online,
            forwarding_proxies: ForwardingProxies::Listed(Vec::new()),
            prevent_proxy_connections: false,
            key_rotation_period_seconds: 60,
            proxy_upstreams: Vec::new(),
            world: WorldSettings::default(),
            max_view_distance: MaxViewDistance::DEFAULT,
            metrics_address: None,
            keep_spawn_loaded: false,
            short_update_tags: None,
        }
    }
}

impl ServerSettings {
    pub fn read(
        lookup: impl Fn(&str) -> Option<String>,
        mut report: impl FnMut(SettingError),
    ) -> Option<Self> {
        let defaults = Self::default();
        let mut reader = Reader::new(&lookup, &mut report);
        let forwarding_proxies = reader
            .read_or_stop(
                "FORWARDING_PROXIES",
                "any, or IP addresses separated by commas",
                forwarding_proxies,
            )
            .unwrap_or(defaults.forwarding_proxies);
        let short_update_tags = short_update_tags(&mut reader);
        let settings = Self {
            short_update_tags,
            bind_address: reader
                .read_or_stop("BIND_ADDRESS", "an IP address", |raw| raw.parse().ok()),
            port: reader.read("PORT", "a port from 1 to 65535", positive),
            compute_threads: reader.read("COMPUTE_THREADS", "a positive count", |raw| {
                raw.parse().ok()
            }),
            dimension_executor: DimensionExecutorSetting::read_from(&mut reader),
            network_read_mode: ReadModeSetting::read_from(&mut reader),
            default_game_mode: reader.read("DEFAULT_GAMEMODE", "a game mode", |raw| {
                raw.to_ascii_lowercase().parse().ok()
            }),
            difficulty: reader
                .read("DIFFICULTY", "a difficulty name or id", |raw| {
                    Difficulty::from_name_or_id(&raw.to_ascii_lowercase())
                })
                .unwrap_or(defaults.difficulty),
            mob_ai: reader.flag("MOB_AI", defaults.mob_ai),
            debug_views: reader.flag("DEBUG_VIEWS", defaults.debug_views),
            lan_announce: reader.flag("LAN_ANNOUNCE", defaults.lan_announce),
            compression_threshold: reader.read("COMPRESSION_THRESHOLD", "a whole number", |raw| {
                raw.parse().ok().map(|threshold: i32| threshold.max(-1))
            }),
            accept_transfers: reader.flag("ACCEPT_TRANSFERS", defaults.accept_transfers),
            enable_status: reader.flag("ENABLE_STATUS", defaults.enable_status),
            hide_online_players: reader.flag("HIDE_ONLINE_PLAYERS", defaults.hide_online_players),
            white_list: reader.flag("WHITE_LIST", defaults.white_list),
            enforce_whitelist: reader.flag("ENFORCE_WHITELIST", defaults.enforce_whitelist),
            max_players: reader.read("MAX_PLAYERS", "a whole number, 0 or more", |raw| {
                raw.parse().ok()
            }),
            max_players_per_ip: reader.read(
                "MAX_PLAYERS_PER_IP",
                "a positive count or off",
                |raw| LimitSetting::parse(raw, |raw| raw.parse().ok()),
            ),
            join_rate: reader.read(
                "JOIN_RATE",
                "logins at once and seconds for one more, such as 3/4, or off",
                |raw| LimitSetting::parse(raw, RateSetting::parse),
            ),
            login_mode: LoginModeSetting::read_from(
                &mut reader,
                &defaults.login_mode,
                &forwarding_proxies,
            )
            .unwrap_or(defaults.login_mode),
            forwarding_proxies,
            prevent_proxy_connections: reader.flag(
                "PREVENT_PROXY_CONNECTIONS",
                defaults.prevent_proxy_connections,
            ),
            key_rotation_period_seconds: reader
                .read(
                    "KEY_ROTATION_PERIOD_SECONDS",
                    "a whole number of seconds",
                    |raw| raw.parse().ok(),
                )
                .unwrap_or(defaults.key_rotation_period_seconds),
            proxy_upstreams: reader
                .read_or_stop(
                    "PROXY_UPSTREAMS",
                    "IP addresses separated by commas",
                    addresses,
                )
                .unwrap_or(defaults.proxy_upstreams),
            world: WorldSettings::read_from(&mut reader),
            max_view_distance: reader
                .read(
                    "MAX_VIEW_DISTANCE",
                    &format!(
                        "columns from {} to {}",
                        MaxViewDistance::MIN.columns(),
                        MaxViewDistance::MAX.columns()
                    ),
                    |raw| raw.parse().ok().and_then(MaxViewDistance::new),
                )
                .unwrap_or(defaults.max_view_distance),
            metrics_address: reader.read("METRICS_ADDRESS", "an IP address with a port", |raw| {
                raw.parse().ok()
            }),
            keep_spawn_loaded: reader.flag("KEEP_SPAWN_LOADED", defaults.keep_spawn_loaded),
        };
        (!reader.refused).then_some(settings)
    }
}

fn short_update_tags<L: Fn(&str) -> Option<String>, R: FnMut(SettingError)>(
    reader: &mut Reader<'_, L, R>,
) -> Option<Vec<ResourceLocationBuf>> {
    let on = reader
        .read_or_stop("SHORT_UPDATE_TAGS", "on or off", flag)
        .unwrap_or_default();
    let keep = reader.read_or_stop(
        "SHORT_UPDATE_TAGS_KEEP",
        "tag ids separated by commas",
        tag_ids,
    );
    if !on && keep.as_ref().is_some_and(|keep| !keep.is_empty()) {
        reader.conflict(
            "SHORT_UPDATE_TAGS_KEEP",
            "is set, but MCRS_SHORT_UPDATE_TAGS is off",
        );
    }
    on.then(|| keep.unwrap_or_default())
}

fn tag_ids(raw: &str) -> Option<Vec<ResourceLocationBuf>> {
    raw.split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(|id| ResourceLocationBuf::read(id.strip_prefix('#').unwrap_or(id)).ok())
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ForwardingMode {
    Off,
    Velocity,
    BungeeCord,
    BungeeCordUnverified,
}

fn forwarding_mode(raw: &str) -> Option<ForwardingMode> {
    match raw.to_ascii_lowercase().as_str() {
        "velocity" => Some(ForwardingMode::Velocity),
        "bungeecord" => Some(ForwardingMode::BungeeCord),
        "bungeecord-unverified" => Some(ForwardingMode::BungeeCordUnverified),
        _ => flag(raw).map(|on| {
            if on {
                ForwardingMode::Velocity
            } else {
                ForwardingMode::Off
            }
        }),
    }
}

fn tokens(raw: &str) -> Vec<Secret> {
    if raw.trim().is_empty() {
        return Vec::new();
    }
    raw.split(',')
        .map(|token| Secret(token.trim().to_owned()))
        .collect()
}

fn forwarding_proxies(raw: &str) -> Option<ForwardingProxies> {
    if raw.eq_ignore_ascii_case("any") {
        return Some(ForwardingProxies::Any);
    }
    if raw.is_empty() {
        return Some(ForwardingProxies::Listed(Vec::new()));
    }
    addresses(raw).map(ForwardingProxies::Listed)
}

fn addresses(raw: &str) -> Option<Vec<IpAddr>> {
    raw.split(',').map(|ip| ip.trim().parse().ok()).collect()
}

fn positive(raw: &str) -> Option<u16> {
    raw.parse().ok().filter(|count| *count > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use alloc::vec::Vec;

    fn read(pairs: &[(&str, &str)]) -> (Option<ServerSettings>, Vec<&'static str>) {
        let mut rejected = Vec::new();
        let settings = ServerSettings::read(
            |name| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| (*value).to_owned())
            },
            |error| rejected.push(error.name),
        );
        (settings, rejected)
    }

    #[test]
    fn each_setting_reads_its_spellings_and_a_bad_value_keeps_the_default() {
        let (settings, rejected) = read(&[
            ("BIND_ADDRESS", " 127.0.0.1 "),
            ("PORT", " 25570 "),
            ("COMPUTE_THREADS", "8"),
            ("DIMENSION_EXECUTOR", " Multi "),
            ("NETWORK_READ_MODE", " IO_uring "),
            ("WORLD_SEED", "-1"),
            ("WORLD_PRESET", " Flat "),
            ("DEFAULT_GAMEMODE", " Survival "),
            ("DIFFICULTY", " Hard "),
            ("MOB_AI", "OFF"),
            ("DEBUG_VIEWS", "on"),
            ("LAN_ANNOUNCE", " No "),
            ("COMPRESSION_THRESHOLD", "-1"),
            ("ACCEPT_TRANSFERS", "Yes"),
            ("ENABLE_STATUS", "of f"),
            ("HIDE_ONLINE_PLAYERS", "1"),
            ("WHITE_LIST", "on"),
            ("ENFORCE_WHITELIST", " True "),
            ("ONLINE_MODE", "off"),
            ("PREVENT_PROXY_CONNECTIONS", "true"),
            ("KEY_ROTATION_PERIOD_SECONDS", " 15 "),
            ("FORWARDING", " BungeeCord "),
            ("FORWARDING_TOKENS", " first, second ,,"),
            ("FORWARDING_PROXIES", " 192.0.2.7 ,::1"),
            ("PROXY_UPSTREAMS", " 192.0.2.1, ::1 "),
            ("LOCAL_PACKS", " worldgen, ,probe "),
            ("SPAWN", " 1.5, 70 ,-3 "),
            ("JOIN_DISTANCE", " 0 "),
            ("MAX_VIEW_DISTANCE", " 96 "),
            ("METRICS_ADDRESS", " 127.0.0.1:9100 "),
            ("KEEP_SPAWN_LOADED", " On "),
            ("MAX_PLAYERS", " 500 "),
            ("MAX_PLAYERS_PER_IP", " OFF "),
            ("JOIN_RATE", " 10 / 2 "),
        ]);
        assert_eq!(
            settings,
            Some(ServerSettings {
                bind_address: Some([127, 0, 0, 1].into()),
                port: Some(25570),
                compute_threads: NonZeroUsize::new(8),
                dimension_executor: DimensionExecutorSetting::Multi,
                network_read_mode: ReadModeSetting::IoUring,
                default_game_mode: Some(GameMode::Survival),
                difficulty: Difficulty::Hard,
                mob_ai: false,
                debug_views: true,
                lan_announce: false,
                compression_threshold: Some(-1),
                short_update_tags: None,
                accept_transfers: true,
                enable_status: true,
                hide_online_players: true,
                white_list: true,
                enforce_whitelist: true,
                prevent_proxy_connections: true,
                key_rotation_period_seconds: 15,
                login_mode: LoginModeSetting::BungeeCord(
                    ["first", "second", "", ""]
                        .map(|token| Secret(token.to_owned()))
                        .to_vec(),
                ),
                forwarding_proxies: ForwardingProxies::Listed(vec![
                    [192, 0, 2, 7].into(),
                    core::net::Ipv6Addr::LOCALHOST.into(),
                ]),
                proxy_upstreams: vec![[192, 0, 2, 1].into(), core::net::Ipv6Addr::LOCALHOST.into()],
                world: WorldSettings {
                    seed: u64::MAX,
                    preset: "flat".to_owned(),
                    local_packs: vec!["worldgen".to_owned(), "probe".to_owned()],
                    spawn: Some([1.5, 70.0, -3.0]),
                    join_distance: Some(0),
                },
                max_view_distance: MaxViewDistance::MAX,
                metrics_address: Some(([127, 0, 0, 1], 9100).into()),
                keep_spawn_loaded: true,
                max_players: Some(500),
                max_players_per_ip: Some(LimitSetting::Off),
                join_rate: Some(LimitSetting::AtMost(RateSetting {
                    at_once: NonZeroU32::new(10).unwrap(),
                    seconds_for_one: NonZeroU32::new(2).unwrap(),
                })),
            })
        );
        assert_eq!(rejected, ["ENABLE_STATUS"]);
    }

    #[test]
    fn fwd_cfg_001_each_spelling_names_its_forwarding_mode() {
        let velocity = LoginModeSetting::Velocity(Secret::default());
        for (login_mode, spellings) in [
            (LoginModeSetting::Offline, &["off", "0", "False", "no"][..]),
            (
                velocity,
                &["velocity", "Velocity", "ON", "1", "true", "yes"],
            ),
            (
                LoginModeSetting::BungeeCord(Vec::new()),
                &["bungeecord", "BungeeCord"],
            ),
            (
                LoginModeSetting::BungeeCordUnverified,
                &["bungeecord-unverified", "BUNGEECORD-UNVERIFIED"],
            ),
        ] {
            for spelling in spellings {
                let expected = ServerSettings {
                    login_mode: login_mode.clone(),
                    ..ServerSettings::default()
                };
                assert_eq!(
                    read(&[("ONLINE_MODE", "off"), ("FORWARDING", spelling)]),
                    (Some(expected), vec![]),
                    "{spelling}"
                );
            }
        }
    }

    #[test]
    fn fwd_cfg_003_a_secret_or_a_token_belongs_to_the_mode_that_uses_it() {
        let secret = |text: &str| Secret(text.to_owned());
        let velocity = LoginModeSetting::Velocity(secret(" a-secret "));
        let tokens = LoginModeSetting::BungeeCord(vec![secret("a-token"), secret("b-token")]);
        let cases = [
            (Some("velocity"), " a-secret ", " ", Some(velocity), &[][..]),
            (
                Some("bungeecord"),
                "",
                "a-token, b-token",
                Some(tokens),
                &[],
            ),
            (None, "a-secret", "", None, &["FORWARDING_SECRET"]),
            (Some("off"), "a-secret", "", None, &["FORWARDING_SECRET"]),
            (
                Some("bungeecord"),
                "a-secret",
                "a-token",
                None,
                &["FORWARDING_SECRET"],
            ),
            (
                Some("bungeecord-unverified"),
                "a-secret",
                "a-token",
                None,
                &["FORWARDING_SECRET", "FORWARDING_TOKENS"],
            ),
            (None, "", "a-token", None, &["FORWARDING_TOKENS"]),
            (
                Some("velocity"),
                "a-secret",
                "a-token",
                None,
                &["FORWARDING_TOKENS"],
            ),
        ];
        for (mode, secret, tokens, login_mode, rejected) in cases {
            let mut pairs = vec![
                ("ONLINE_MODE", "off"),
                ("FORWARDING_SECRET", secret),
                ("FORWARDING_TOKENS", tokens),
            ];
            pairs.extend(mode.map(|mode| ("FORWARDING", mode)));
            let expected = login_mode.map(|login_mode| ServerSettings {
                login_mode,
                ..ServerSettings::default()
            });
            assert_eq!(
                read(&pairs),
                (expected, rejected.to_vec()),
                "{mode:?} {secret:?} {tokens:?}"
            );
        }
    }

    #[test]
    fn fwd_cfg_002_forwarding_with_online_mode_names_the_online_mode() {
        for mode in ["velocity", "bungeecord", "bungeecord-unverified"] {
            assert_eq!(
                read(&[("FORWARDING", mode)]),
                (None, vec!["ONLINE_MODE"]),
                "{mode}"
            );
        }
    }

    #[test]
    fn fwd_cfg_004_the_list_of_proxies_belongs_to_a_forwarding_mode() {
        let none = ForwardingProxies::Listed(Vec::new());
        let cases = [
            ("velocity", " Any ", Some(ForwardingProxies::Any), &[][..]),
            ("velocity", " ", Some(none.clone()), &[]),
            ("off", "", Some(none), &[]),
            ("off", "any", None, &["FORWARDING_PROXIES"]),
        ];
        for (mode, proxies, expected, rejected) in cases {
            let (settings, names) = read(&[
                ("ONLINE_MODE", "off"),
                ("FORWARDING", mode),
                ("FORWARDING_PROXIES", proxies),
            ]);
            assert_eq!(
                (settings.map(|settings| settings.forwarding_proxies), names),
                (expected, rejected.to_vec()),
                "{mode} {proxies:?}"
            );
        }
    }

    #[test]
    fn fwd_bc_005_neither_debug_nor_an_error_prints_a_secret_or_a_token() {
        for mode in ["velocity", "bungeecord", "off"] {
            let mut printed = Vec::new();
            let settings = ServerSettings::read(
                |name| match name {
                    "FORWARDING" => Some(mode.to_owned()),
                    "FORWARDING_SECRET" if mode != "bungeecord" => Some("a-secret".to_owned()),
                    "FORWARDING_TOKENS" if mode != "velocity" => Some("a-token".to_owned()),
                    _ => None,
                },
                |error| printed.push(format!("{error} {error:?}")),
            );
            printed.push(format!("{settings:?}"));
            for text in printed {
                assert!(
                    !text.contains("a-secret") && !text.contains("a-token"),
                    "{text}"
                );
            }
        }
    }

    #[test]
    fn an_unreadable_address_or_proxy_setting_gives_no_settings() {
        for (name, value) in [
            ("BIND_ADDRESS", "localhost"),
            ("NETWORK_READ_MODE", "uring"),
            ("FORWARDING", "enabled"),
            ("FORWARDING_PROXIES", "velocity"),
            ("PROXY_UPSTREAMS", "192.0.2.1,localhost"),
        ] {
            assert_eq!(
                read(&[
                    (name, value),
                    ("ONLINE_MODE", "off"),
                    ("FORWARDING", "velocity"),
                ]),
                (None, vec![name]),
                "{value}"
            );
        }
    }

    #[test]
    fn values_out_of_range_are_reported() {
        let (settings, rejected) = read(&[
            ("PORT", "0"),
            ("COMPUTE_THREADS", "0"),
            ("MAX_PLAYERS", "-1"),
            ("MAX_PLAYERS_PER_IP", "0"),
            ("JOIN_RATE", "3/0"),
            ("WORLD_SEED", "18446744073709551615"),
            ("DEFAULT_GAMEMODE", "hardcore"),
            ("DIFFICULTY", "4"),
            ("MOB_AI", "2"),
            ("ONLINE_MODE", "maybe"),
            ("KEY_ROTATION_PERIOD_SECONDS", "-5"),
            ("LOCAL_PACKS", "worldgen,../mcrs"),
            ("SPAWN", "1,2"),
            ("JOIN_DISTANCE", "33"),
            ("MAX_VIEW_DISTANCE", "1"),
            ("METRICS_ADDRESS", "9100"),
        ]);
        let settings = settings.unwrap();
        assert_eq!(settings.world.seed, u64::MAX, "an unsigned seed reads");
        assert_eq!(
            (
                settings.port,
                settings.compute_threads,
                settings.default_game_mode,
                settings.difficulty,
                settings.mob_ai
            ),
            (None, None, None, Difficulty::Easy, true)
        );
        assert_eq!(
            rejected,
            [
                "PORT",
                "COMPUTE_THREADS",
                "DEFAULT_GAMEMODE",
                "DIFFICULTY",
                "MOB_AI",
                "MAX_PLAYERS",
                "MAX_PLAYERS_PER_IP",
                "JOIN_RATE",
                "ONLINE_MODE",
                "KEY_ROTATION_PERIOD_SECONDS",
                "LOCAL_PACKS",
                "SPAWN",
                "JOIN_DISTANCE",
                "MAX_VIEW_DISTANCE",
                "METRICS_ADDRESS"
            ]
        );
    }
}
