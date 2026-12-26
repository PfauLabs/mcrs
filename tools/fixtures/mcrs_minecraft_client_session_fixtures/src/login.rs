use anyhow::Context as _;
use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundLogin;
use mcrs_minecraft_protocol_field::player::PlayerSpawnInfo;
use mcrs_minecraft_resource_id::Id;

pub const OWN_PLAYER: i32 = 7;

pub fn spawn_info(game_mode: GameMode) -> anyhow::Result<PlayerSpawnInfo> {
    let dimension_type =
        Id::checked(0, 1).context("the test registries hold one dimension type")?;
    Ok(PlayerSpawnInfo::new(
        dimension_type,
        OVERWORLD.into(),
        game_mode,
        63,
    ))
}

pub fn login(game_mode: GameMode) -> anyhow::Result<ClientboundLogin> {
    Ok(ClientboundLogin {
        player_id: OWN_PLAYER,
        hardcore: false,
        dimensions: Vec::new(),
        max_players: VarInt(20),
        chunk_radius: VarInt(8),
        simulation_distance: VarInt(8),
        reduced_debug_info: false,
        show_death_screen: true,
        do_limited_crafting: false,
        player_spawn_info: spawn_info(game_mode)?,
        online_mode: false,
        enforces_secure_chat: false,
    })
}
