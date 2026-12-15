use bevy_ecs::component::Component;
use mcrs_minecraft_mob_ai::Cadence;
use mcrs_minecraft_mob_control::PathEnd;
use mcrs_minecraft_mob_view::Intents;

#[derive(Component, Clone, Debug, PartialEq, Eq, Hash)]
pub struct MobMind<B: Send + Sync + 'static>(pub B);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BrainCadence(pub Cadence);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BrainWake {
    pub tick: u64,
    pub ended_path: Option<PathEnd>,
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct PendingIntents(pub Option<Intents>);
