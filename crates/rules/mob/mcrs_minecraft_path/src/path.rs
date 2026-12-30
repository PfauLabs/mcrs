use crate::Node;
use alloc::vec::Vec;
use mcrs_voxel::BlockPos;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathStatus {
    Reached,
    NoWay,
    SearchLimit,
}

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Path {
    pub nodes: Vec<Node>,
    pub target: BlockPos,
    pub status: PathStatus,
    pub next: usize,
    pub reach: u32,
}

impl Default for Path {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            target: BlockPos::new(0, 0, 0),
            status: PathStatus::NoWay,
            next: 0,
            reach: 0,
        }
    }
}

impl Path {
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.target = BlockPos::new(0, 0, 0);
        self.status = PathStatus::NoWay;
        self.next = 0;
        self.reach = 0;
    }
}
