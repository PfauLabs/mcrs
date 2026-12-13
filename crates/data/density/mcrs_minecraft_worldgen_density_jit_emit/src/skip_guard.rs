use mcrs_minecraft_worldgen_density::density_node::{BinaryOp, Node, NodeId};

#[derive(Clone, Copy)]
pub(crate) enum CheapSide {
    Left,
    Right,
}

#[derive(Clone, Copy)]
pub(crate) enum SkipRule {
    Bound { op: BinaryOp, cheap: CheapSide },
    Lerp,
    Scale,
}

#[derive(Clone, Copy)]
pub(crate) struct SkipGuard {
    pub(crate) cheap: NodeId,
    pub(crate) rule: SkipRule,
    pub(crate) bound: f32,
}

pub(crate) struct Choice {
    pub(crate) selector: NodeId,
    pub(crate) arms: Vec<NodeId>,
}

pub(crate) fn choice_arms(node: &Node) -> Option<Choice> {
    match node {
        Node::RangeChoice {
            input,
            when_in,
            when_out,
            ..
        } => Some(Choice {
            selector: *input,
            arms: vec![*when_in, *when_out],
        }),
        Node::IntervalSelect {
            input,
            thresholds,
            arms,
        } => {
            let sorted = thresholds
                .windows(2)
                .all(|pair| matches!(pair, [low, high] if low < high));
            (sorted && arms.len() == thresholds.len() + 1).then(|| Choice {
                selector: *input,
                arms: arms.to_vec(),
            })
        }
        _ => None,
    }
}
