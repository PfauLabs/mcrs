use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_game_mode::PlayerGameMode;

pub(crate) fn ignores_attacks(unloaded: bool, mode: &PlayerGameMode, dying: bool) -> bool {
    unloaded || mode.0 == GameMode::Spectator || dying
}
