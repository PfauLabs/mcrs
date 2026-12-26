use mcrs_minecraft_debug_value::PathCountdown;
use mcrs_minecraft_debug_value::PathNode;
use mcrs_minecraft_debug_value::PathRoute;
use mcrs_minecraft_engine_mob_navigation::SearchTrace;
use mcrs_minecraft_mob_control::PathWalk;
use mcrs_minecraft_mob_control::waypoint_distance;
use mcrs_minecraft_path::Node;
use mcrs_minecraft_path::Path;
use mcrs_minecraft_path::PathStatus;
use mcrs_minecraft_wire::VarInt;

pub(crate) fn countdown(walk: &PathWalk) -> PathCountdown {
    PathCountdown(VarInt(
        i32::try_from(walk.stuck_countdown()).unwrap_or(i32::MAX),
    ))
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

pub(crate) fn write_path(route: &mut PathRoute, path: &Path, width: f32) {
    route.reached = is_reached(path);
    route.next = next_node(path);
    route.target = path.target;
    route.waypoint_distance = waypoint_distance(width);
    route.nodes.clear();
    route.nodes.extend(path.nodes.iter().map(path_node));
    if route.targets.is_empty() {
        route.targets.push(PathNode::target(path.target));
    }
}

pub(crate) fn write_search(route: &mut PathRoute, trace: SearchTrace<'_>) {
    route.open.clear();
    route.open.extend(trace.open.iter().map(path_node));
    route.closed.clear();
    route.closed.extend(trace.closed.iter().map(path_node));
    route.targets.clear();
    route.targets.push(PathNode::target(trace.target));
}

pub(crate) fn clear_route(route: &mut PathRoute) {
    route.nodes.clear();
    route.open.clear();
    route.closed.clear();
    route.targets.clear();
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
        kind: VarInt(node.kind as i32),
        total_cost: node.f,
    }
}
