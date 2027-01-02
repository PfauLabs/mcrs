use crate::density_node::NodeId;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ScheduleError {
    #[error("guard cones overlap without nesting at nodes {0} and {1}")]
    OverlappingCones(NodeId, NodeId),
    #[error("node {0} is scheduled twice")]
    ScheduledTwice(NodeId),
    #[error("the schedule holds {scheduled} nodes, but the column order holds {ordered}")]
    DroppedNodes { scheduled: usize, ordered: usize },
    #[error("the schedule evaluates node {node} before its input {input}")]
    InputAfterNode { node: NodeId, input: NodeId },
    #[error("a guard reads node {0} before it is evaluated")]
    SelectorAfterGuard(NodeId),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProgramError {
    #[error(
        "a program needs one axis set and one range per node, got {nodes} nodes, {axes} axis sets and {ranges} ranges"
    )]
    Shape {
        nodes: usize,
        axes: usize,
        ranges: usize,
    },
    #[error(transparent)]
    Schedule(#[from] ScheduleError),
}
