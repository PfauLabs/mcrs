use bevy_ecs::schedule::SystemSet;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HealthSet {
    PacketRequests,
    Count,
    PlayerTick,
    PlayerCooldown,
    PlayerCount,
    Requests,
    Clamp,
    FrameRequests,
}
