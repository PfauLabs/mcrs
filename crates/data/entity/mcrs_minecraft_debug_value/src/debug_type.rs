use mcrs_minecraft_wire::Decode;
use mcrs_minecraft_wire::Encode;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Encode, Decode)]
pub enum DebugType {
    DedicatedServerTickTime,
    Bees,
    Brains,
    Breezes,
    GoalSelectors,
    EntityPaths,
    EntityBlockIntersections,
    BeeHives,
    Pois,
    RedstoneWireOrientations,
    VillageSections,
    Raids,
    Structures,
    GameEventListeners,
    NeighborUpdates,
    GameEvents,
}
