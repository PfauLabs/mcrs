use glam::DVec3;
use mcrs_minecraft_mob_ai::GoalWorld;
use mcrs_minecraft_mob_ai::Turn;
use mcrs_minecraft_mob_view::Intents;
use mcrs_minecraft_mob_view::MobView;
use mcrs_minecraft_mob_view::PathIntent;
use mcrs_minecraft_mob_view::Progress;
use mcrs_voxel::BlockPos;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PathTrack {
    route: Route,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum Route {
    #[default]
    None,
    Walking,
}

impl PathTrack {
    #[must_use]
    pub fn is_running(&self, view: &MobView) -> bool {
        self.route == Route::Walking && view.path == Progress::Running
    }

    pub fn request<W: GoalWorld + ?Sized, P: ?Sized>(
        &mut self,
        turn: &Turn<'_, W, P>,
        target: DVec3,
        speed_modifier: f32,
        intents: &mut Intents,
    ) {
        intents.path = Some(
            if let Some(end) = turn.world.route(turn.view.position, BlockPos::from(target)) {
                self.route = Route::Walking;
                PathIntent::Walk {
                    target: end,
                    speed_modifier,
                }
            } else {
                self.route = Route::None;
                PathIntent::Clear
            },
        );
    }

    pub fn clear(&mut self, intents: &mut Intents) {
        self.route = Route::None;
        intents.path = Some(PathIntent::Clear);
    }
}
