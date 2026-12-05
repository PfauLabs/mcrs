use crate::density_node::{Node, NodeId};
use mcrs_minecraft_noise::strata::{AXIS_Y, Axes, NO_AXES};

pub(crate) fn hoist_top_surface_inputs(nodes: &mut [Node], axes: &[Axes]) {
    for id in 0..nodes.len() {
        let Some(&Node::FindTopSurface { density, .. }) = nodes.get(id) else {
            continue;
        };
        let frontier = xz_frontier(nodes, axes, density);
        if let Some(Node::FindTopSurface { hoisted, .. }) = nodes.get_mut(id) {
            *hoisted = frontier;
        }
    }
}

fn xz_frontier(nodes: &[Node], axes: &[Axes], root: NodeId) -> Box<[NodeId]> {
    let axes_of = |id: NodeId| axes.get(id as usize).copied().unwrap_or(NO_AXES);
    if axes_of(root) & AXIS_Y == 0 {
        return Box::new([]);
    }
    let mut reached = vec![false; nodes.len()];
    let mut frontier = vec![false; nodes.len()];
    if let Some(reached) = reached.get_mut(root as usize) {
        *reached = true;
    }
    let upstream = nodes.get(..=root as usize).unwrap_or_default();
    for (i, node) in upstream.iter().enumerate().rev() {
        if reached.get(i) != Some(&true) {
            continue;
        }
        node.visit_local_inputs(&mut |j| {
            let hoistable = !matches!(
                nodes.get(j as usize),
                Some(Node::Interpolated { .. } | Node::Slice { .. })
            );
            let slot = match axes_of(j) {
                NO_AXES => None,
                axes if axes & AXIS_Y != 0 => reached.get_mut(j as usize),
                _ if hoistable => frontier.get_mut(j as usize),
                _ => None,
            };
            if let Some(slot) = slot {
                *slot = true;
            }
        });
    }
    (0..nodes.len() as NodeId)
        .filter(|&id| frontier.get(id as usize) == Some(&true))
        .collect()
}
