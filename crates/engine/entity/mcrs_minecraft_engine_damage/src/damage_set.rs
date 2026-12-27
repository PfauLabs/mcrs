use bevy_ecs::schedule::SystemSet;

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DamageSet {
    PacketRequests,
    PacketCollect,
    PacketFilter,
    PacketApply,
    PacketReport,
    Count,
    Collect,
    CollectCrowds,
    Filter,
    Apply,
    PlayerTick,
    PlayerCooldown,
    PlayerCollect,
    PlayerFilter,
    PlayerApply,
    PlayerCount,
    Report,
    Requests,
    Clamp,
    FrameRequests,
}
