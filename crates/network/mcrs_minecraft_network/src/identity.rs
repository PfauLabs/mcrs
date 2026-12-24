use mcrs_minecraft_resource::{ResourceLocation, rl};

pub const COMMIT_HASH: &str = match option_env!("MCRS_COMMIT_HASH") {
    Some(hash) => hash,
    None => "unknown",
};

pub const BRAND: &str = concat!("PfauLabs/mcrs@", env!("CARGO_PKG_VERSION"));

pub const MOD_ENTRY: ResourceLocation<'static> = rl!("pfaulabs:mcrs");

pub const COMMIT_PROPERTY: ResourceLocation<'static> = rl!("mcrs:commit");
