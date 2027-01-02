use mcrs_minecraft_noise::strata::{AXIS_X, AXIS_Y, AXIS_Z, Axes, NO_AXES};
use mcrs_minecraft_worldgen_density::density_node::{Node, NodeId, node_axes};
use mcrs_minecraft_worldgen_density::program::Program;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Variation {
    Constant,
    Vertical,
    Horizontal,
    Volume,
}

pub struct NodeGraph<'a> {
    program: &'a Program,
    target: NodeId,
    sorted: Vec<NodeId>,
    axes: Vec<Axes>,
}

impl<'a> NodeGraph<'a> {
    pub fn new(program: &'a Program, target: NodeId) -> Self {
        let mut graph = Self {
            program,
            target,
            sorted: Vec::new(),
            axes: vec![NO_AXES; program.nodes().len()],
        };
        let mut visited = vec![false; program.nodes().len()];
        graph.visit(target, &mut visited);
        graph
    }

    fn visit(&mut self, id: NodeId, visited: &mut [bool]) {
        match visited.get_mut(id as usize) {
            Some(seen) if !*seen => *seen = true,
            _ => return,
        }
        let node = self.program.node(id);
        node.visit_inputs(&mut |input| self.visit(input, visited));
        let axes = node_axes(node, &self.axes);
        if let Some(slot) = self.axes.get_mut(id as usize) {
            *slot = axes;
        }
        self.sorted.push(id);
    }

    pub fn program(&self) -> &'a Program {
        self.program
    }

    pub(crate) fn target(&self) -> NodeId {
        self.target
    }

    pub fn nodes(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.sorted.iter().copied()
    }

    pub fn node(&self, id: NodeId) -> &'a Node {
        self.program.node(id)
    }

    pub fn variation(&self, id: NodeId) -> Variation {
        let axes = self.axes.get(id as usize).copied().unwrap_or(NO_AXES);
        let horizontal = axes & (AXIS_X | AXIS_Z) != 0;
        let vertical = axes & AXIS_Y != 0;
        match (horizontal, vertical) {
            (false, false) => Variation::Constant,
            (false, true) => Variation::Vertical,
            (true, false) => Variation::Horizontal,
            (true, true) => Variation::Volume,
        }
    }

    pub(crate) fn resolve(&self, id: NodeId) -> NodeId {
        resolve(self.program, id)
    }
}

pub fn resolve(program: &Program, id: NodeId) -> NodeId {
    let mut id = id;
    while let Node::Interpolated { input, .. } = program.node(id) {
        id = *input;
    }
    id
}
