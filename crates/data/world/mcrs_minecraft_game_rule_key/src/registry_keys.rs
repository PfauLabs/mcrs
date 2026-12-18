use mcrs_minecraft_resource::{Registered, RegistryKey};

pub const GAME_RULE: RegistryKey<crate::game_rule_keys::GameRule> =
    <crate::game_rule_keys::GameRule as Registered>::REGISTRY;
