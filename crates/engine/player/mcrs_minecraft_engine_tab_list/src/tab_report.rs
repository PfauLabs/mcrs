use crate::outbound_tab_player::OutboundTabPlayer;
use crate::tab_node::OutboundTabNode;

#[derive(Debug, Default)]
pub struct TabReport {
    pub players: Vec<OutboundTabPlayer>,
    pub nodes: Vec<OutboundTabNode>,
}
