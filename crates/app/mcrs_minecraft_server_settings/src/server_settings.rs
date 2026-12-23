use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use core::net::{IpAddr, SocketAddr};
use core::num::NonZeroUsize;

use mcrs_minecraft_core::Difficulty;
use mcrs_minecraft_game_mode::GameMode;

use crate::setting_error::{SettingError, SettingOutcome, SettingProblem};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoginModeSetting {
    Online,
    Offline,
    Velocity(Secret),
    BungeeCord(Vec<Secret>),
    BungeeCordUnverified,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret(pub String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct ServerSettings {
    pub port: Option<u16>,
    pub compute_threads: Option<NonZeroUsize>,
    pub world_seed: u64,
    pub world_preset: String,
    pub default_game_mode: Option<GameMode>,
    pub difficulty: Difficulty,
    pub mob_ai: bool,
    pub lan_announce: bool,
    pub compression_threshold: Option<i32>,
    pub accept_transfers: bool,
    pub enable_status: bool,
    pub hide_online_players: bool,
    pub login_mode: LoginModeSetting,
    pub prevent_proxy_connections: bool,
    pub key_rotation_period_seconds: u32,
    pub proxy_upstreams: Vec<IpAddr>,
    pub local_packs: Vec<String>,
    pub spawn: Option<[f64; 3]>,
    pub join_distance: Option<u8>,
    pub metrics_address: Option<SocketAddr>,
    pub keep_spawn_loaded: bool,
}

impl Default for ServerSettings {
    fn default() -> Self {
        Self {
            port: None,
            compute_threads: None,
            world_seed: 0,
            world_preset: "normal".to_owned(),
            default_game_mode: None,
            difficulty: Difficulty::Easy,
            mob_ai: true,
            lan_announce: true,
            compression_threshold: None,
            accept_transfers: false,
            enable_status: true,
            hide_online_players: false,
            login_mode: LoginModeSetting::Online,
            prevent_proxy_connections: false,
            key_rotation_period_seconds: 60,
            proxy_upstreams: Vec::new(),
            local_packs: Vec::new(),
            spawn: None,
            join_distance: None,
            metrics_address: None,
            keep_spawn_loaded: false,
        }
    }
}

impl ServerSettings {
    pub fn read(
        lookup: impl Fn(&str) -> Option<String>,
        mut report: impl FnMut(SettingError),
    ) -> Self {
        let defaults = Self::default();
        let mut reader = Reader {
            lookup: &lookup,
            report: &mut report,
        };
        Self {
            port: reader.read("PORT", "a port from 1 to 65535", positive),
            compute_threads: reader.read("COMPUTE_THREADS", "a positive count", |raw| {
                raw.parse().ok()
            }),
            world_seed: reader
                .read("WORLD_SEED", "a signed or an unsigned 64-bit number", seed)
                .unwrap_or(defaults.world_seed),
            world_preset: reader
                .read("WORLD_PRESET", "a preset name", |raw| {
                    (!raw.is_empty()).then(|| raw.to_lowercase())
                })
                .unwrap_or(defaults.world_preset),
            default_game_mode: reader.read("DEFAULT_GAMEMODE", "a game mode", |raw| {
                raw.to_ascii_lowercase().parse().ok()
            }),
            difficulty: reader
                .read("DIFFICULTY", "a difficulty name or id", |raw| {
                    Difficulty::from_name_or_id(&raw.to_ascii_lowercase())
                })
                .unwrap_or(defaults.difficulty),
            mob_ai: reader.flag("MOB_AI", defaults.mob_ai),
            lan_announce: reader.flag("LAN_ANNOUNCE", defaults.lan_announce),
            compression_threshold: reader.read("COMPRESSION_THRESHOLD", "a whole number", |raw| {
                raw.parse().ok()
            }),
            accept_transfers: reader.flag("ACCEPT_TRANSFERS", defaults.accept_transfers),
            enable_status: reader.flag("ENABLE_STATUS", defaults.enable_status),
            hide_online_players: reader.flag("HIDE_ONLINE_PLAYERS", defaults.hide_online_players),
            login_mode: reader
                .login_mode(&defaults.login_mode)
                .unwrap_or(defaults.login_mode),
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
                    |raw| raw.split(',').map(|ip| ip.trim().parse().ok()).collect(),
                )
                .unwrap_or(defaults.proxy_upstreams),
            local_packs: reader
                .read(
                    "LOCAL_PACKS",
                    "pack folder names separated by commas",
                    |raw| {
                        raw.split(',')
                            .map(str::trim)
                            .filter(|name| !name.is_empty())
                            .map(|name| pack_folder(name).then(|| name.to_owned()))
                            .collect()
                    },
                )
                .unwrap_or(defaults.local_packs),
            spawn: reader.read("SPAWN", "x,y,z in blocks", |raw| {
                let mut at = raw.split(',').map(|part| {
                    part.trim()
                        .parse::<f64>()
                        .ok()
                        .filter(|value| value.is_finite())
                });
                let spot = [at.next()??, at.next()??, at.next()??];
                at.next().is_none().then_some(spot)
            }),
            join_distance: reader.read("JOIN_DISTANCE", "columns from 0 to 32", |raw| {
                raw.parse().ok().filter(|columns| *columns <= 32)
            }),
            metrics_address: reader.read("METRICS_ADDRESS", "an IP address with a port", |raw| {
                raw.parse().ok()
            }),
            keep_spawn_loaded: reader.flag("KEEP_SPAWN_LOADED", defaults.keep_spawn_loaded),
        }
    }
}

struct Reader<'a, L, R> {
    lookup: &'a L,
    report: &'a mut R,
}

impl<L: Fn(&str) -> Option<String>, R: FnMut(SettingError)> Reader<'_, L, R> {
    fn read<T>(
        &mut self,
        name: &'static str,
        expected: &'static str,
        parse: impl FnOnce(&str) -> Option<T>,
    ) -> Option<T> {
        self.read_with(name, expected, SettingOutcome::KeepsDefault, parse)
    }

    fn read_or_stop<T>(
        &mut self,
        name: &'static str,
        expected: &'static str,
        parse: impl FnOnce(&str) -> Option<T>,
    ) -> Option<T> {
        self.read_with(name, expected, SettingOutcome::StopsStart, parse)
    }

    fn read_with<T>(
        &mut self,
        name: &'static str,
        expected: &'static str,
        outcome: SettingOutcome,
        parse: impl FnOnce(&str) -> Option<T>,
    ) -> Option<T> {
        let value = (self.lookup)(name)?;
        let parsed = parse(value.trim());
        if parsed.is_none() {
            (self.report)(SettingError {
                name,
                problem: SettingProblem::Unreadable { value, expected },
                outcome,
            });
        }
        parsed
    }

    fn flag(&mut self, name: &'static str, default: bool) -> bool {
        self.read(name, "on or off", flag).unwrap_or(default)
    }

    fn login_mode(&mut self, default: &LoginModeSetting) -> Option<LoginModeSetting> {
        let online = self.flag("ONLINE_MODE", *default == LoginModeSetting::Online);
        let secret = Secret((self.lookup)("FORWARDING_SECRET").unwrap_or_default());
        let tokens = (self.lookup)("FORWARDING_TOKENS").map_or_else(Vec::new, |raw| tokens(&raw));
        let forwarding = if (self.lookup)("FORWARDING").is_some() {
            self.read_or_stop(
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
                forwarding != ForwardingMode::Off && online,
                "ONLINE_MODE",
                "is on, but proxy forwarding needs MCRS_ONLINE_MODE=off",
            ),
        ];
        let mut refused = false;
        for (_, name, conflict) in conflicts.into_iter().filter(|(found, ..)| *found) {
            refused = true;
            (self.report)(SettingError {
                name,
                problem: SettingProblem::Conflict(conflict),
                outcome: SettingOutcome::StopsStart,
            });
        }
        (!refused).then_some(match forwarding {
            ForwardingMode::Off if online => LoginModeSetting::Online,
            ForwardingMode::Off => LoginModeSetting::Offline,
            ForwardingMode::Velocity => LoginModeSetting::Velocity(secret),
            ForwardingMode::BungeeCord => LoginModeSetting::BungeeCord(tokens),
            ForwardingMode::BungeeCordUnverified => LoginModeSetting::BungeeCordUnverified,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ForwardingMode {
    Off,
    Velocity,
    BungeeCord,
    BungeeCordUnverified,
}

fn flag(raw: &str) -> Option<bool> {
    match raw.to_ascii_lowercase().as_str() {
        "on" | "1" | "true" | "yes" => Some(true),
        "off" | "0" | "false" | "no" => Some(false),
        _ => None,
    }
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

fn pack_folder(name: &str) -> bool {
    !matches!(name, "." | "..") && !name.contains(['/', '\\'])
}

fn positive(raw: &str) -> Option<u16> {
    raw.parse().ok().filter(|count| *count > 0)
}

fn seed(raw: &str) -> Option<u64> {
    raw.parse::<i64>()
        .map(|seed| seed as u64)
        .or_else(|_| raw.parse::<u64>())
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;
    use alloc::{format, vec};

    fn read(pairs: &[(&str, &str)]) -> (ServerSettings, Vec<&'static str>) {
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
            ("PORT", " 25570 "),
            ("COMPUTE_THREADS", "8"),
            ("WORLD_SEED", "-1"),
            ("WORLD_PRESET", " Flat "),
            ("DEFAULT_GAMEMODE", " Survival "),
            ("DIFFICULTY", " Hard "),
            ("MOB_AI", "OFF"),
            ("LAN_ANNOUNCE", " No "),
            ("COMPRESSION_THRESHOLD", "-1"),
            ("ACCEPT_TRANSFERS", "Yes"),
            ("ENABLE_STATUS", "of f"),
            ("HIDE_ONLINE_PLAYERS", "1"),
            ("ONLINE_MODE", "off"),
            ("PREVENT_PROXY_CONNECTIONS", "true"),
            ("KEY_ROTATION_PERIOD_SECONDS", " 15 "),
            ("FORWARDING", " BungeeCord "),
            ("FORWARDING_TOKENS", " first, second ,,"),
            ("PROXY_UPSTREAMS", " 192.0.2.1, ::1 "),
            ("LOCAL_PACKS", " worldgen, ,probe "),
            ("SPAWN", " 1.5, 70 ,-3 "),
            ("JOIN_DISTANCE", " 0 "),
            ("METRICS_ADDRESS", " 127.0.0.1:9100 "),
            ("KEEP_SPAWN_LOADED", " On "),
        ]);
        assert_eq!(
            settings,
            ServerSettings {
                port: Some(25570),
                compute_threads: NonZeroUsize::new(8),
                world_seed: u64::MAX,
                world_preset: "flat".to_owned(),
                default_game_mode: Some(GameMode::Survival),
                difficulty: Difficulty::Hard,
                mob_ai: false,
                lan_announce: false,
                compression_threshold: Some(-1),
                accept_transfers: true,
                enable_status: true,
                hide_online_players: true,
                prevent_proxy_connections: true,
                key_rotation_period_seconds: 15,
                login_mode: LoginModeSetting::BungeeCord(
                    ["first", "second", "", ""]
                        .map(|token| Secret(token.to_owned()))
                        .to_vec(),
                ),
                proxy_upstreams: vec![[192, 0, 2, 1].into(), core::net::Ipv6Addr::LOCALHOST.into()],
                local_packs: vec!["worldgen".to_owned(), "probe".to_owned()],
                spawn: Some([1.5, 70.0, -3.0]),
                join_distance: Some(0),
                metrics_address: Some(([127, 0, 0, 1], 9100).into()),
                keep_spawn_loaded: true,
            }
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
                    (expected, vec![]),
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
        let on = LoginModeSetting::Online;
        let cases = [
            (Some("velocity"), " a-secret ", " ", velocity, &[][..]),
            (Some("bungeecord"), "", "a-token, b-token", tokens, &[]),
            (None, "a-secret", "", on.clone(), &["FORWARDING_SECRET"]),
            (
                Some("off"),
                "a-secret",
                "",
                on.clone(),
                &["FORWARDING_SECRET"],
            ),
            (
                Some("bungeecord"),
                "a-secret",
                "a-token",
                on.clone(),
                &["FORWARDING_SECRET"],
            ),
            (
                Some("bungeecord-unverified"),
                "a-secret",
                "a-token",
                on.clone(),
                &["FORWARDING_SECRET", "FORWARDING_TOKENS"],
            ),
            (None, "", "a-token", on.clone(), &["FORWARDING_TOKENS"]),
            (
                Some("velocity"),
                "a-secret",
                "a-token",
                on,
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
            let expected = ServerSettings {
                login_mode,
                ..ServerSettings::default()
            };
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
                (ServerSettings::default(), vec!["ONLINE_MODE"]),
                "{mode}"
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
    fn values_out_of_range_are_reported() {
        let (settings, rejected) = read(&[
            ("PORT", "0"),
            ("COMPUTE_THREADS", "0"),
            ("WORLD_SEED", "18446744073709551615"),
            ("DEFAULT_GAMEMODE", "hardcore"),
            ("DIFFICULTY", "4"),
            ("MOB_AI", "2"),
            ("ONLINE_MODE", "maybe"),
            ("KEY_ROTATION_PERIOD_SECONDS", "-5"),
            ("FORWARDING", "enabled"),
            ("PROXY_UPSTREAMS", "192.0.2.1,localhost"),
            ("LOCAL_PACKS", "worldgen,../mcrs"),
            ("SPAWN", "1,2"),
            ("JOIN_DISTANCE", "33"),
            ("METRICS_ADDRESS", "9100"),
        ]);
        assert_eq!(settings.world_seed, u64::MAX, "an unsigned seed reads");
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
                "ONLINE_MODE",
                "FORWARDING",
                "KEY_ROTATION_PERIOD_SECONDS",
                "PROXY_UPSTREAMS",
                "LOCAL_PACKS",
                "SPAWN",
                "JOIN_DISTANCE",
                "METRICS_ADDRESS"
            ]
        );
    }
}
