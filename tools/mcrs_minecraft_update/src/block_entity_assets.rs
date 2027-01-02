use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use mcrs_minecraft_captures::capture;

use crate::error::UpdateError;
use serde::Serialize;

use mcrs_minecraft_block_entity_oracle::artefact::{
    Artefacts, Cube, LayerRecord, Part, PartTransform,
};
use mcrs_minecraft_block_entity_oracle::shapes::{
    self as block_entity_shapes, BlockShapes, GeometrySource,
};

const GEOMETRY_DIRECTORY: &str = "mcrs/entity/geometry/block";
const DATA_DIRECTORY: &str = "mcrs/block_entity_model/minecraft";
const SHAPE_ORIGIN_HEIGHT: f64 = 24.0;

#[derive(Serialize)]
struct GeometryFile {
    format_version: &'static str,
    #[serde(rename = "minecraft:geometry")]
    geometries: Vec<Geometry>,
}

#[derive(Serialize)]
struct Geometry {
    description: Description,
    bones: Vec<Bone>,
}

#[derive(Serialize)]
struct Description {
    identifier: String,
    texture_width: f64,
    texture_height: f64,
}

#[derive(Serialize)]
struct Bone {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent: Option<String>,
    pivot: [f64; 3],
    #[serde(skip_serializing_if = "is_zero")]
    rotation: [f64; 3],
    #[serde(skip_serializing_if = "Vec::is_empty")]
    cubes: Vec<GeometryCube>,
}

#[derive(Serialize)]
struct GeometryCube {
    origin: [f64; 3],
    size: [f64; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    inflate: Option<f64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    mirror: bool,
    uv: CubeUv,
}

#[derive(Serialize)]
#[serde(untagged)]
enum CubeUv {
    Box([f64; 2]),
    ByFace(BTreeMap<&'static str, FaceUv>),
}

#[derive(Serialize)]
struct FaceUv {
    uv: [f64; 2],
    uv_size: [f64; 2],
}

#[derive(Serialize)]
struct DataFile {
    layers: Vec<DataLayer>,
}

#[derive(Serialize)]
struct DataLayer {
    #[serde(skip_serializing_if = "Option::is_none")]
    when: Option<String>,
    geometry: String,
    texture: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    tint: Option<u8>,
    surface: &'static str,
    back_faces: bool,
    placement: [[f64; 4]; 3],
}

fn is_zero(values: &[f64; 3]) -> bool {
    values.iter().all(|value| *value == 0.0)
}

fn round(value: f64, step: f64) -> f64 {
    (value / step).round() * step + 0.0
}

fn model_units(value: f64) -> f64 {
    round(value, 1e-6)
}

fn box_rect(
    face: &str,
    [u, v]: [f64; 2],
    size: [f64; 3],
    mirror: bool,
) -> Result<[f64; 4], UpdateError> {
    let [w, h, d] = size;
    let face = match (mirror, face) {
        (true, "east") => "west",
        (true, "west") => "east",
        (_, face) => face,
    };
    let [u1, v1, u2, v2] = match face {
        "east" => [u, v + d, u + d, v + d + h],
        "north" => [u + d, v + d, u + d + w, v + d + h],
        "west" => [u + d + w, v + d, u + 2.0 * d + w, v + d + h],
        "south" => [u + 2.0 * d + w, v + d, u + 2.0 * d + 2.0 * w, v + d + h],
        "up" => [u + d + w, v + d, u + d, v],
        "down" => [u + d + 2.0 * w, v, u + d + w, v + d],
        other => return Err(not_a_face(other)),
    };
    Ok(if mirror {
        [u2, v1, u1, v2]
    } else {
        [u1, v1, u2, v2]
    })
}

fn not_a_face(name: &str) -> UpdateError {
    UpdateError::Invalid(format!("{name} is not a face"))
}

fn face_name(name: &str) -> Result<&'static str, UpdateError> {
    Ok(match name {
        "east" => "east",
        "north" => "north",
        "west" => "west",
        "south" => "south",
        "up" => "up",
        "down" => "down",
        other => return Err(not_a_face(other)),
    })
}

fn per_face_uv(cube: &Cube) -> Result<BTreeMap<&'static str, FaceUv>, UpdateError> {
    cube.faces
        .iter()
        .map(|face| {
            let name = face_name(&face.internal_direction)?;
            let [u1, v1, u2, v2] = box_rect(name, cube.uv, cube.size, cube.mirror)?;
            let uv = match name {
                "up" | "down" => FaceUv {
                    uv: [u2, v2],
                    uv_size: [u1 - u2, v1 - v2],
                },
                _ => FaceUv {
                    uv: [u1, v1],
                    uv_size: [u2 - u1, v2 - v1],
                },
            };
            Ok((name, uv))
        })
        .collect()
}

fn offset(base: [f64; 3], scale: f64, by: [f64; 3]) -> [f64; 3] {
    let [x, y, z] = base;
    let [dx, dy, dz] = by;
    [x + scale * dx, y + scale * dy, z + scale * dz]
}

struct Frame {
    pivot: [f64; 3],
    scale: f64,
}

fn convert_part(
    part: &Part,
    path: &str,
    parent: Option<&str>,
    frame: &Frame,
    pose: Option<&BTreeMap<String, PartTransform>>,
    bones: &mut Vec<Bone>,
) -> Result<(), UpdateError> {
    let (position, rotation, scale) = match pose.and_then(|parts| parts.get(path)) {
        Some(posed) => (posed.position, posed.rotation, posed.scale),
        None => (part.pivot, part.rotation, part.scale),
    };
    let [k, ky, kz] = scale;
    assert!(k == ky && k == kz, "{path} has a scale that is not uniform");
    let pivot = offset(frame.pivot, frame.scale, position);
    let own_scale = frame.scale * k;
    let cubes = part
        .cubes
        .iter()
        .map(|cube| {
            let [g, gy, gz] = cube.inflate;
            assert!(
                g == gy && g == gz,
                "{path} has an inflate that is not uniform"
            );
            assert_eq!(cube.uv_scale, [1.0, 1.0], "{path} has a uv_scale");
            assert_eq!(
                cube.faces.len(),
                cube.visible_faces.len(),
                "{path} lists faces that are not visible"
            );
            let corner = offset(pivot, own_scale, cube.corner);
            let size = cube.size.map(|extent| own_scale * extent);
            let inflate = own_scale * g;
            let boxed = own_scale == 1.0
                && cube.faces.len() == 6
                && cube.size.iter().all(|extent| extent.fract() == 0.0);
            Ok(GeometryCube {
                origin: [
                    corner[0],
                    SHAPE_ORIGIN_HEIGHT - (corner[1] + size[1]),
                    corner[2],
                ]
                .map(model_units),
                size: size.map(model_units),
                inflate: (inflate != 0.0).then(|| model_units(inflate)),
                mirror: boxed && cube.mirror,
                uv: if boxed {
                    CubeUv::Box(cube.uv)
                } else {
                    CubeUv::ByFace(per_face_uv(cube)?)
                },
            })
        })
        .collect::<Result<_, UpdateError>>()?;
    bones.push(Bone {
        name: part.name.clone(),
        parent: parent.map(str::to_owned),
        pivot: [pivot[0], SHAPE_ORIGIN_HEIGHT - pivot[1], pivot[2]].map(model_units),
        rotation: rotation.map(|radians| model_units(radians.to_degrees())),
        cubes,
    });
    let frame = Frame {
        pivot,
        scale: own_scale,
    };
    for child in &part.children {
        let child_path = format!("{path}/{}", child.name);
        convert_part(child, &child_path, Some(&part.name), &frame, pose, bones)?;
    }
    Ok(())
}

fn convert(
    entry: &LayerRecord,
    identifier: String,
    pose: Option<&BTreeMap<String, PartTransform>>,
) -> Result<GeometryFile, UpdateError> {
    let root = &entry.root;
    let root_pose = pose.and_then(|parts| parts.get("root"));
    let identity = |pivot: [f64; 3], rotation: [f64; 3], scale: [f64; 3]| {
        pivot == [0.0; 3] && rotation == [0.0; 3] && scale == [1.0; 3]
    };
    assert!(
        identity(root.pivot, root.rotation, root.scale) && root.cubes.is_empty(),
        "the top part of {} is not empty",
        entry.model
    );
    assert!(
        root_pose.is_none_or(|posed| identity(posed.position, posed.rotation, posed.scale)),
        "the pose moves the top part of {}",
        entry.model
    );
    let mut bones = Vec::new();
    let frame = Frame {
        pivot: [0.0; 3],
        scale: 1.0,
    };
    for child in &root.children {
        let path = format!("{}/{}", root.name, child.name);
        convert_part(child, &path, None, &frame, pose, &mut bones)?;
    }
    Ok(GeometryFile {
        format_version: "1.12.0",
        geometries: vec![Geometry {
            description: Description {
                identifier,
                texture_width: entry.texture_width,
                texture_height: entry.texture_height,
            },
            bones,
        }],
    })
}

fn geometry_file(artefacts: &Artefacts, source: &GeometrySource) -> Result<String, UpdateError> {
    let incomplete = || {
        UpdateError::Invalid(format!(
            "the artefacts have no model or no pose for {}",
            source.identifier
        ))
    };
    let entry = artefacts
        .layer_entry(source.model, source.layer)
        .ok_or_else(incomplete)?;
    let pose = source
        .pose
        .map(|case| {
            artefacts
                .pose(case, source.model, source.layer)
                .ok_or_else(incomplete)
        })
        .transpose()?;
    to_json(&convert(entry, source.identifier(), pose)?)
}

fn data_file(block: &BlockShapes) -> Result<String, UpdateError> {
    let mut layers = Vec::new();
    for case in &block.cases {
        let when = (!case.conditions.is_empty()).then(|| {
            case.conditions
                .iter()
                .map(|(property, value)| {
                    format!("q.block_state('{property}') == {}", value.molang())
                })
                .collect::<Vec<_>>()
                .join(" && ")
        });
        for shape in &case.shapes {
            let rows = shape.placement.transpose().to_cols_array_2d();
            layers.push(DataLayer {
                when: when.clone(),
                geometry: shape.geometry.identifier(),
                texture: shape.texture.clone(),
                tint: shape.tint,
                surface: shape.surface,
                back_faces: shape.back_faces,
                placement: [rows[0], rows[1], rows[2]]
                    .map(|row| row.map(|value| round(value, 1e-9))),
            });
        }
    }
    to_json(&DataFile { layers })
}

fn to_json<T: Serialize>(value: &T) -> Result<String, UpdateError> {
    let pretty = serde_json::to_string_pretty(value)
        .map_err(|source| UpdateError::json("a block entity file", source))?;
    let mut text = collapse_number_arrays(&pretty);
    text.push('\n');
    Ok(text)
}

fn collapse_number_arrays(pretty: &str) -> String {
    let mut out = String::with_capacity(pretty.len());
    let mut rest = pretty;
    while let Some((before, after)) = rest.split_once('[') {
        out.push_str(before);
        out.push('[');
        rest = after;
        if let Some((numbers, tail)) = split_number_array(after) {
            let compact: String = numbers.split_whitespace().collect();
            out.push_str(&compact.replace(',', ", "));
            out.push(']');
            rest = tail;
        }
    }
    out.push_str(rest);
    out
}

fn split_number_array(opened: &str) -> Option<(&str, &str)> {
    let mut depth = 1;
    for (at, c) in opened.char_indices() {
        match c {
            '[' => depth += 1,
            ']' => depth -= 1,
            '{' | '"' => return None,
            _ => {}
        }
        if depth == 0 {
            return Some((opened.get(..at)?, opened.get(at..)?.strip_prefix(']')?));
        }
    }
    None
}

fn generate() -> Result<BTreeMap<PathBuf, String>, UpdateError> {
    let artefacts = Artefacts::parse(
        &capture("entity_models")?.text()?,
        &capture("block_entity_poses")?.text()?,
    )
    .map_err(|error| UpdateError::json("block entity artefacts", error))?;
    let mut files = BTreeMap::new();
    for source in &block_entity_shapes::GEOMETRIES {
        let path = Path::new(GEOMETRY_DIRECTORY).join(format!("{}.json", source.identifier));
        files.insert(path, geometry_file(&artefacts, source)?);
    }
    let blocks =
        block_entity_shapes::all().map_err(|error| UpdateError::Invalid(format!("{error:#}")))?;
    for block in blocks {
        let path = Path::new(DATA_DIRECTORY).join(format!("{}.json", block.path()));
        files.insert(path, data_file(&block)?);
    }
    Ok(files)
}

fn checked_in(assets: &Path) -> Result<Vec<PathBuf>, UpdateError> {
    let mut found = Vec::new();
    for directory in [GEOMETRY_DIRECTORY, DATA_DIRECTORY] {
        let Ok(entries) = fs::read_dir(assets.join(directory)) else {
            continue;
        };
        for entry in entries {
            let entry = entry.map_err(|error| UpdateError::io(directory, error))?;
            found.push(Path::new(directory).join(entry.file_name()));
        }
    }
    Ok(found)
}

fn differences(
    assets: &Path,
    generated: &BTreeMap<PathBuf, String>,
) -> Result<Vec<String>, UpdateError> {
    let mut found = Vec::new();
    for path in checked_in(assets)? {
        if !generated.contains_key(&path) {
            found.push(format!("assets/{} is written by no shape", path.display()));
        }
    }
    for (path, text) in generated {
        match fs::read_to_string(assets.join(path)) {
            Ok(held) if held == *text => {}
            Ok(_) => found.push(format!("assets/{} is stale", path.display())),
            Err(_) => found.push(format!("assets/{} is missing", path.display())),
        }
    }
    Ok(found)
}

pub fn check(root: &Path) -> Result<(), UpdateError> {
    let found = differences(&root.join("assets"), &generate()?)?;
    if found.is_empty() {
        Ok(())
    } else {
        Err(UpdateError::BlockEntitiesDiffer(found))
    }
}

pub fn write(root: &Path) -> Result<(), UpdateError> {
    let assets = root.join("assets");
    let generated = generate()?;
    for path in checked_in(&assets)? {
        if !generated.contains_key(&path) {
            fs::remove_file(assets.join(&path)).map_err(|error| UpdateError::io(&path, error))?;
            println!("removed assets/{}", path.display());
        }
    }
    for (path, text) in &generated {
        let target = assets.join(path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|error| UpdateError::io(parent, error))?;
        }
        if fs::read_to_string(&target).is_ok_and(|held| held == *text) {
            continue;
        }
        fs::write(&target, text).map_err(|error| UpdateError::io(&target, error))?;
        println!("wrote assets/{}", path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checked_in_block_entity_files_are_what_the_generator_writes() {
        let root = std::fs::canonicalize("../..").unwrap();
        check(&root).expect("the block entity files are current");
    }
}
