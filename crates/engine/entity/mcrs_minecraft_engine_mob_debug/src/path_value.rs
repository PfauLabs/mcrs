use mcrs_minecraft_debug_value::DebugPath;
use mcrs_minecraft_debug_value::PathNode;
use mcrs_minecraft_debug_value::PathRoute;
use mcrs_minecraft_debug_value::PathTypeId;
use mcrs_minecraft_engine_mob_navigation::SearchTrace;
use mcrs_minecraft_mob_control::PathWalk;
use mcrs_minecraft_mob_control::waypoint_distance;
use mcrs_minecraft_path::Node;
use mcrs_minecraft_path::Path;
use mcrs_minecraft_path::PathStatus;
use mcrs_minecraft_wire::VarInt;

pub(crate) fn countdown(walk: &PathWalk) -> VarInt {
    VarInt(i32::try_from(walk.stuck_countdown()).unwrap_or(i32::MAX))
}

pub(crate) fn is_shown(route: &PathRoute, path: &Path, width: f32) -> bool {
    route.reached == is_reached(path)
        && route.next == next_node(path)
        && route.target == path.target
        && route.waypoint_distance == waypoint_distance(width)
        && path
            .nodes
            .iter()
            .map(path_node)
            .eq(route.nodes.iter().copied())
}

pub(crate) fn path_value(
    walk: &PathWalk,
    width: f32,
    trace: Option<SearchTrace<'_>>,
    shown: Option<&DebugPath>,
) -> Option<DebugPath> {
    let path = walk.path()?;
    let (open, closed, targets) = match (trace, shown) {
        (Some(trace), _) => (
            trace.open.iter().map(path_node).collect(),
            trace.closed.iter().map(path_node).collect(),
            vec![PathNode::target(trace.target)],
        ),
        (None, Some(shown)) => (
            shown.route.open.clone(),
            shown.route.closed.clone(),
            shown.route.targets.clone(),
        ),
        (None, None) => (Vec::new(), Vec::new(), vec![PathNode::target(path.target)]),
    };
    Some(DebugPath {
        route: PathRoute {
            reached: is_reached(path),
            next: next_node(path),
            target: path.target,
            nodes: path.nodes.iter().map(path_node).collect(),
            open,
            closed,
            targets,
            waypoint_distance: waypoint_distance(width),
        },
        countdown: countdown(walk),
    })
}

fn is_reached(path: &Path) -> bool {
    path.status == PathStatus::Reached
}

fn next_node(path: &Path) -> i32 {
    i32::try_from(path.next).unwrap_or(i32::MAX)
}

fn path_node(node: &Node) -> PathNode {
    PathNode {
        x: node.position.x,
        y: node.position.y,
        z: node.position.z,
        walked: node.walked,
        malus: node.malus,
        closed: node.closed,
        kind: PathTypeId(VarInt(node.kind as i32)),
        total_cost: node.f,
    }
}
