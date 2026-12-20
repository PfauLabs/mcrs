use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::query::{Changed, With, Without};
use bevy_ecs::system::{Commands, Populated};
use mcrs_minecraft_engine_damage::Dying;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_player::HiddenPlayer;
use mcrs_minecraft_engine_player::PlayerSignal;
use mcrs_minecraft_replication::MobSignal;

pub(crate) fn hide_dead_players(
    players: Populated<(Entity, &Dying), (With<Player>, Without<HiddenPlayer>, Changed<Dying>)>,
    mut signals: MessageWriter<PlayerSignal>,
    mut commands: Commands,
) {
    for (player, dying) in &players {
        if dying.state().corpse_removed() {
            signals.write(PlayerSignal::new(player, MobSignal::Removed));
            commands.entity(player).insert(HiddenPlayer);
        }
    }
}
