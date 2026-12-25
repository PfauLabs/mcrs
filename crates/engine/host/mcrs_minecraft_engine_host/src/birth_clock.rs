use bevy_app::{App, FixedFirst, Plugin};
use bevy_ecs::prelude::*;
use mcrs_minecraft_engine_tick::BirthClock;

pub struct BirthClockPlugin;

impl Plugin for BirthClockPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BirthClock>();
        app.add_systems(FixedFirst, advance_birth_clock);
    }
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::ungated_system,
        reason = "advances the birth clock by one on every fixed tick"
    )
)]
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::missed_set_if_neq,
        reason = "the counter changes on every write, so a comparison never skips one"
    )
)]
pub(crate) fn advance_birth_clock(mut clock: ResMut<BirthClock>) {
    clock.0 = clock.0.saturating_add(1);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::server_state_host_plugin::ServerStateHostPlugin;
    use crate::world_state::{OpenedLevel, WorldStatePlugin};
    use bevy_app::Startup;
    use mcrs_minecraft_engine_bus::{GameTime, OutboundPlayerPacket};
    use mcrs_minecraft_engine_cells::AUTOSAVE_INTERVAL;
    use mcrs_minecraft_engine_dimension::{WorldSave, WorldSource};
    use mcrs_minecraft_environment::WorldClocks;
    use mcrs_minecraft_save::LevelDat;

    fn run(save: &Path, ticks: u32) -> [u64; 2] {
        run_from(save, 0, ticks)
    }

    fn run_from(save: &Path, time: i64, ticks: u32) -> [u64; 2] {
        let mut app = App::new();
        app.add_message::<OutboundPlayerPacket>();
        app.init_resource::<GameTime>();
        app.init_resource::<WorldClocks>();
        app.add_plugins((ServerStateHostPlugin, WorldStatePlugin, BirthClockPlugin));
        app.insert_resource(WorldSource(save.to_path_buf()));
        app.insert_resource(WorldSave(save.to_path_buf()));
        app.insert_resource(OpenedLevel(LevelDat {
            time,
            ..LevelDat::default()
        }));
        app.world_mut().run_schedule(Startup);
        let start = app.world().resource::<BirthClock>().0;
        for _ in 0..ticks {
            app.world_mut().run_schedule(FixedFirst);
        }
        [start, app.world().resource::<BirthClock>().0]
    }

    #[test]
    fn an_unreadable_birth_clock_is_left_alone_and_the_clock_starts_from_the_game_time() {
        let save = std::env::temp_dir().join(format!(
            "mcrs_birth_clock_unreadable_{}",
            std::process::id()
        ));
        std::fs::remove_dir_all(&save).ok();
        let path = save.join("data/mcrs/birth_clock.dat");
        std::fs::create_dir_all(path.parent().expect("a data directory")).expect("a save");
        let broken = b"not a saved clock";
        std::fs::write(&path, broken).expect("a broken clock");

        let [start, end] = run_from(&save, 1000, AUTOSAVE_INTERVAL + 5);
        let kept = std::fs::read(&path).expect("the broken clock");
        std::fs::remove_dir_all(&save).ok();

        assert_eq!(start, 1000, "the clock starts from the game time");
        assert_eq!(end, 1000 + u64::from(AUTOSAVE_INTERVAL) + 5);
        assert_eq!(kept, broken, "the unreadable file is not replaced");
    }

    #[test]
    fn cmp_013_birth_ticks_do_not_repeat_after_a_restart() {
        let save = std::env::temp_dir().join(format!("mcrs_birth_clock_{}", std::process::id()));
        let [first_start, first_end] = run(&save, AUTOSAVE_INTERVAL + 5);
        let [second_start, _] = run(&save, 1);
        let [third_start, _] = run(&save, 0);
        std::fs::remove_dir_all(&save).ok();

        assert_eq!(first_start, 0, "a new save starts at its game time");
        assert!(
            second_start > first_end,
            "the clock continues above every used tick"
        );
        assert!(
            third_start > second_start,
            "also after a run shorter than a save interval"
        );
    }
}
