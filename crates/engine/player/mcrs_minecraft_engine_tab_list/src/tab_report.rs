use crate::outbound_tab_player::OutboundTabPlayer;
use crate::tab_node::OutboundTabNode;

#[derive(Debug, Default)]
pub struct TabReport {
    pub players: Vec<OutboundTabPlayer>,
    pub nodes: Vec<OutboundTabNode>,
}

impl TabReport {
    pub fn append(&mut self, other: Self) {
        self.players.extend(other.players);
        self.nodes.extend(other.nodes);
    }
}
