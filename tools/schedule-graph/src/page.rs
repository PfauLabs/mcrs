use std::collections::BTreeMap;

use anyhow::Result;
use serde::Serialize;

use crate::dot::{Graph, crate_colors};
use crate::model::ScheduleModel;

const TEMPLATE: &str = include_str!("page.html");

#[derive(Serialize)]
struct Schedule<'a> {
    name: &'a str,
    systems: Vec<System<'a>>,
    edges: Vec<(usize, usize)>,
    hazards: &'a [(usize, usize)],
    colors: BTreeMap<&'a str, String>,
    graphs: Vec<View<'a>>,
}

#[derive(Serialize)]
struct System<'a> {
    label: &'a str,
    name: &'a str,
    krate: &'a str,
    phase: String,
    sync: bool,
    exclusive: bool,
    conditions: usize,
}

#[derive(Serialize)]
struct View<'a> {
    name: &'a str,
    members: &'a [usize],
    largest: &'a [usize],
    svg: &'a str,
}

fn schedule<'a>(model: &'a ScheduleModel, graphs: &'a [(Graph, Option<String>)]) -> Schedule<'a> {
    let all: Vec<usize> = (0..model.systems().len()).collect();
    Schedule {
        name: &model.name,
        systems: model
            .systems()
            .iter()
            .map(|system| System {
                label: &system.label,
                name: &system.full_name,
                krate: &system.krate,
                phase: system.place.name(),
                sync: system.sync_point,
                exclusive: system.exclusive,
                conditions: system.run_conditions,
            })
            .collect(),
        edges: model.reduced_edges(&all),
        hazards: &model.hazards,
        colors: crate_colors(model),
        graphs: graphs
            .iter()
            .filter_map(|(graph, svg)| {
                let svg = svg.as_deref()?;
                Some(View {
                    name: &graph.name,
                    members: &graph.members,
                    largest: &graph.largest,
                    svg: svg.find("<svg").map_or(svg, |start| &svg[start..]),
                })
            })
            .collect(),
    }
}

pub(crate) fn page(schedules: &[(ScheduleModel, Vec<(Graph, Option<String>)>)]) -> Result<String> {
    let data: Vec<Schedule> = schedules
        .iter()
        .map(|(model, graphs)| schedule(model, graphs))
        .collect();
    let json = serde_json::to_string(&data)?.replace("</", "<\\/");
    Ok(TEMPLATE.replace("__DATA__", &json))
}
