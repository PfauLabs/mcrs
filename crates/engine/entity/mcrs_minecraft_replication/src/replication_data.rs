use crate::mob_report::MobReport;
use crate::player_data::PlayerData;
use crate::worn_stacks::WornStacks;

#[derive(Clone, Debug, PartialEq)]
pub enum ReplicationData {
    Player(PlayerData),
    Mob(MobReport),
    Equipment(WornStacks),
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

impl From<WornStacks> for ReplicationData {
    fn from(stacks: WornStacks) -> Self {
        Self::Equipment(stacks)
    }
}
