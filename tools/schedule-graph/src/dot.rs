use std::collections::BTreeMap;
use std::fmt::Write;

use crate::model::{Phase, Place, ScheduleModel};

const SYNC_COLOR: &str = "#d62728";
const CELLS_PER_ROW: usize = 3;

pub(crate) struct Graph {
    pub(crate) name: String,
    pub(crate) members: Vec<usize>,
    pub(crate) largest: Vec<usize>,
    pub(crate) dot: String,
}

pub(crate) fn crate_colors(model: &ScheduleModel) -> BTreeMap<&str, String> {
    let mut colors: BTreeMap<&str, String> = model
        .systems()
        .iter()
        .map(|system| (system.krate.as_str(), String::new()))
        .collect();
    for (index, color) in colors.values_mut().enumerate() {
        *color = pastel(index);
    }
    colors
}

fn pastel(index: usize) -> String {
    let hue = (index * 137) % 360;
    let (low, high) = if index.is_multiple_of(2) {
        (178, 250)
    } else {
        (205, 242)
    };
    let ramp = |offset: usize| {
        let position = (hue + offset) % 360;
        let rise = match position {
            0..60 => position,
            60..180 => 60,
            180..240 => 240 - position,
            _ => 0,
        };
        low + (high - low) * rise / 60
    };
    format!("#{:02x}{:02x}{:02x}", ramp(120), ramp(0), ramp(240))
}

fn color<'a>(colors: &'a BTreeMap<&str, String>, krate: &str) -> &'a str {
    colors.get(krate).map_or("", String::as_str)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn header(title: &str, direction: &str) -> String {
    format!(
        "digraph \"{title}\" {{\n\
         rankdir={direction}; nodesep=0.15; ranksep=0.3; newrank=true;\n\
         fontname=\"Helvetica\"; labelloc=t; labeljust=l; fontsize=20;\n\
         node [shape=box, style=\"filled,rounded\", fontname=\"Helvetica\", fontsize=12, height=0.3, color=\"#555555\"];\n\
         edge [color=\"#77777799\", arrowsize=0.6];\n"
    )
}

fn phase_graph(
    model: &ScheduleModel,
    schedule: usize,
    members: &[usize],
    largest: &[usize],
) -> String {
    let colors = crate_colors(model);
    let mut dot = header(&model.name, "TB");
    for (node, system) in members
        .iter()
        .filter_map(|&node| Some((node, model.system(node)?)))
    {
        let mut attributes = format!(
            "id=\"n-{schedule}-{node}\", label=\"{}\", fillcolor=\"{}\"",
            system.label.replace('\\', "\\\\").replace('"', "\\\""),
            color(&colors, &system.krate)
        );
        if system.sync_point {
            let _ = write!(
                attributes,
                ", shape=octagon, style=filled, fillcolor=\"{SYNC_COLOR}\", fontcolor=white"
            );
        } else if system.exclusive {
            attributes.push_str(", peripheries=2");
        }
        if largest.contains(&node) {
            attributes.push_str(", penwidth=3, color=\"#1a7f37\"");
        }
        let _ = writeln!(dot, "n{node} [{attributes}];");
    }
    for (from, to) in model.reduced_edges(members) {
        let _ = writeln!(dot, "n{from} -> n{to} [id=\"e-{schedule}-{from}-{to}\"];");
    }
    dot.push_str("}\n");
    dot
}

fn overview(model: &ScheduleModel, schedule: usize, places: &[(Place, Vec<usize>)]) -> String {
    let colors = crate_colors(model);
    let mut dot = header(&model.name, "LR");
    dot.push_str(
        "node [shape=plain, style=\"\"];\nedge [color=\"#333333\", penwidth=3, arrowsize=1.2];\n",
    );
    for (place, members) in places {
        let sync_points = members
            .iter()
            .filter(|&&node| model.system(node).is_some_and(|system| system.sync_point))
            .count();
        let mut table = format!(
            "<TABLE BORDER=\"1\" CELLBORDER=\"0\" CELLSPACING=\"3\" CELLPADDING=\"3\" BGCOLOR=\"#fafafa\">\
             <TR><TD COLSPAN=\"{}\"><FONT POINT-SIZE=\"22\"><B>{}</B></FONT><BR/>{} systems, {sync_points} sync points</TD></TR>",
            CELLS_PER_ROW + 1,
            place.name(),
            members.len() - sync_points,
        );
        for (depth, level) in model.levels(members).iter().enumerate() {
            let shade = if depth.is_multiple_of(2) {
                "#e4e4e4"
            } else {
                "#f4f4f4"
            };
            let rows = level.chunks(CELLS_PER_ROW).count();
            for (row, chunk) in level.chunks(CELLS_PER_ROW).enumerate() {
                table.push_str("<TR>");
                if row == 0 {
                    let _ = write!(
                        table,
                        "<TD ROWSPAN=\"{rows}\" BGCOLOR=\"{shade}\" VALIGN=\"TOP\"><B>{}</B></TD>",
                        depth + 1
                    );
                }
                for (node, system) in chunk
                    .iter()
                    .filter_map(|&node| Some((node, model.system(node)?)))
                {
                    let (fill, label) = if system.sync_point {
                        (
                            SYNC_COLOR,
                            format!("<FONT COLOR=\"white\">{}</FONT>", escape(&system.label)),
                        )
                    } else {
                        (color(&colors, &system.krate), escape(&system.label))
                    };
                    let _ = write!(
                        table,
                        "<TD ID=\"n-{schedule}-{node}\" HREF=\"#\" TITLE=\"{}\" BGCOLOR=\"{fill}\">{label}</TD>",
                        escape(&system.full_name)
                    );
                }
                for _ in chunk.len()..CELLS_PER_ROW {
                    table.push_str("<TD></TD>");
                }
                table.push_str("</TR>");
            }
        }
        table.push_str("</TABLE>");
        let _ = writeln!(dot, "\"{}\" [label=<{table}>];", place.name());
    }
    let shown: Vec<Place> = places.iter().map(|(place, _)| *place).collect();
    for (from, to) in place_order(&shown) {
        let _ = writeln!(dot, "\"{}\" -> \"{}\";", from.name(), to.name());
    }
    dot.push_str("}\n");
    dot
}

fn place_order(places: &[Place]) -> Vec<(Place, Place)> {
    let phases: Vec<Phase> = places
        .iter()
        .filter_map(|place| match place {
            Place::In(phase) => Some(*phase),
            _ => None,
        })
        .collect();
    let mut order: Vec<(Place, Place)> = phases
        .iter()
        .zip(phases.iter().skip(1))
        .filter(|&(&from, &to)| !places.contains(&Place::Between(from, to)))
        .map(|(&from, &to)| (Place::In(from), Place::In(to)))
        .collect();
    for &place in places {
        let (from, to) = match place {
            Place::Between(from, to) => (Some(from), Some(to)),
            Place::Before(to) => (None, Some(to)),
            Place::After(from) => (Some(from), None),
            Place::In(_) | Place::Unordered => continue,
        };
        let before = from.and_then(|from| phases.iter().rfind(|&&phase| phase <= from));
        let after = to.and_then(|to| phases.iter().find(|&&phase| phase >= to));
        order.extend(before.map(|&phase| (Place::In(phase), place)));
        order.extend(after.map(|&phase| (place, Place::In(phase))));
    }
    order
}

pub(crate) fn graphs(
    model: &ScheduleModel,
    schedule: usize,
    only: Option<&str>,
    crate_filter: Option<&str>,
) -> Vec<Graph> {
    let places: Vec<(Place, Vec<usize>)> = model
        .places()
        .into_iter()
        .filter(|place| only.is_none_or(|only| place.name().eq_ignore_ascii_case(only)))
        .map(|place| (place, model.members(place, crate_filter)))
        .filter(|(_, members)| !members.is_empty())
        .collect();
    let mut graphs = Vec::new();
    if only.is_none() && !places.is_empty() {
        graphs.push(Graph {
            name: "overview".to_owned(),
            members: places
                .iter()
                .flat_map(|(_, members)| members.iter().copied())
                .collect(),
            largest: Vec::new(),
            dot: overview(model, schedule, &places),
        });
    }
    for (place, members) in places {
        let largest = model.largest_parallel_group(&members);
        graphs.push(Graph {
            name: place.name(),
            dot: phase_graph(model, schedule, &members, &largest),
            members,
            largest,
        });
    }
    graphs
}
