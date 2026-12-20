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
    Filter,
    Apply,
    Report,
    PlayerCount,
    Requests,
    Clamp,
    FrameRequests,
}
