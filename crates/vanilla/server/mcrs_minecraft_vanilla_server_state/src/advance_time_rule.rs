use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_shared::ServerEdit;
use mcrs_minecraft_environment::AdvanceTime;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;

pub(crate) fn apply_advance_time_rule(edit: On<ServerEdit>, advance: Option<ResMut<AdvanceTime>>) {
    if let ServerEdit::GameRule {
        rule: GameRule::AdvanceTime,
        value,
    } = *edit.event()
        && let Some(mut advance) = advance
    {
        advance.set_if_neq(AdvanceTime(value != 0));
    }
}

#[cfg(test)]
mod tests {
    use crate::ServerStatePlugin;
    use bevy_app::App;
    use mcrs_minecraft_engine_bus::{GameTime, OutboundPlayerPacket};
    use mcrs_minecraft_engine_dimension::{WorldSave, WorldSource};
    use mcrs_minecraft_engine_host::{OpenedLevel, ServerStateHostPlugin, WorldStatePlugin};
    use mcrs_minecraft_environment::{AdvanceTime, WorldClocks};
    use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
    use mcrs_minecraft_save::write_game_rules;

    #[test]
    fn a_save_with_the_rule_advance_time_off_stops_the_clocks_at_load() {
        let dir =
            std::env::temp_dir().join(format!("mcrs-advance-time-rule-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut saved = mcrs_minecraft_save::GameRules::default();
        saved.set(GameRule::AdvanceTime, 0);
        write_game_rules(&dir, &saved).unwrap();

        let mut app = App::new();
        app.add_message::<OutboundPlayerPacket>();
        app.insert_resource(WorldSource(dir.clone()));
        app.insert_resource(WorldSave(dir.clone()));
        app.insert_resource(OpenedLevel(mcrs_minecraft_save::LevelDat::default()));
        app.init_resource::<GameTime>();
        app.init_resource::<WorldClocks>();
        app.insert_resource(AdvanceTime(true));
        app.add_plugins((ServerStateHostPlugin, WorldStatePlugin, ServerStatePlugin));
        app.update();

        assert!(!app.world().resource::<AdvanceTime>().0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
