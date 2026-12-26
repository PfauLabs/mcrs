use mcrs_minecraft_engine_shared::GameProfile;
use mcrs_minecraft_profile::ProfileProperties;
use mcrs_minecraft_protocol::uuid::Uuid;

pub fn test_profile() -> GameProfile {
    GameProfile {
        id: Uuid::from_u128(0x1234),
        username: "persisted".to_owned(),
        properties: ProfileProperties::default(),
    }
}
