use crate::mob_report::MobReport;
use crate::player_data::PlayerData;
use crate::seen_stacks::SeenStacks;

#[derive(Clone, Debug, PartialEq)]
pub enum ReplicationData {
    Player(PlayerData),
    Mob(MobReport),
    Equipment(SeenStacks),
}

impl From<PlayerData> for ReplicationData {
    fn from(data: PlayerData) -> Self {
        Self::Player(data)
    }
}

impl From<MobReport> for ReplicationData {
    fn from(report: MobReport) -> Self {
        Self::Mob(report)
    }
}

impl From<SeenStacks> for ReplicationData {
    fn from(stacks: SeenStacks) -> Self {
        Self::Equipment(stacks)
    }
}
