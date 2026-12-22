use crate::metadata::{Kind, Workspace};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Layer {
    Base,
    Wire,
    Network,
    Data,
    Rules,
    Engine,
    Render,
    Vanilla,
    App,
}

impl Layer {
    fn parse(name: &str) -> Option<Layer> {
        match name {
            "base" => Some(Layer::Base),
            "wire" => Some(Layer::Wire),
            "network" => Some(Layer::Network),
            "data" => Some(Layer::Data),
            "rules" => Some(Layer::Rules),
            "engine" => Some(Layer::Engine),
            "render" => Some(Layer::Render),
            "vanilla" => Some(Layer::Vanilla),
            "app" => Some(Layer::App),
            _ => None,
        }
    }

    fn rank(self) -> u8 {
        match self {
            Layer::Base => 0,
            Layer::Wire => 1,
            Layer::Network => 2,
            Layer::Data => 3,
            Layer::Rules => 4,
            Layer::Engine | Layer::Render => 5,
            Layer::Vanilla => 6,
            Layer::App => 7,
        }
    }

    fn may_depend_on(self, target: Layer) -> bool {
        match (self, target) {
            (Layer::Render | Layer::App, Layer::Render) => true,
            (_, Layer::Render) => false,
            (Layer::Render, Layer::Network | Layer::Engine) => false,
            _ => target.rank() <= self.rank(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    Layer(Layer),
    Outside,
}

fn place(dir: &str) -> Result<Place, String> {
    let dir = dir.replace('\\', "/");
    let mut parts = dir.split('/');
    if parts.next() != Some("crates") {
        return Ok(Place::Outside);
    }
    let layer = parts.next().unwrap_or_default();
    Layer::parse(layer)
        .map(Place::Layer)
        .ok_or_else(|| format!("{dir} lies in crates/{layer}, which is not a layer"))
}

fn allowed(from: &str, to: &str, kind: Kind) -> Result<bool, String> {
    let Place::Layer(from) = place(from)? else {
        return Ok(true);
    };
    Ok(match (place(to)?, kind) {
        (_, Kind::Build) => true,
        (Place::Outside, kind) => kind == Kind::Dev,
        (Place::Layer(to), _) => from.may_depend_on(to),
    })
}

const UNTYPED_ERRORS: &str = "anyhow";

pub fn check(workspace: &Workspace) -> Result<String, String> {
    let dirs: BTreeMap<&str, &str> = workspace
        .packages
        .iter()
        .map(|package| (package.name.as_str(), package.dir.as_str()))
        .collect();
    let mut forbidden = Vec::new();
    let mut untyped = Vec::new();
    for package in &workspace.packages {
        for dependency in &package.dependencies {
            if dependency.name == UNTYPED_ERRORS
                && dependency.kind == Kind::Normal
                && place(&package.dir)? != Place::Outside
            {
                untyped.push(format!("{} ({})", package.name, package.dir));
            }
            let Some(to) = dirs.get(dependency.name.as_str()) else {
                continue;
            };
            if !allowed(&package.dir, to, dependency.kind)? {
                forbidden.push(format!(
                    "{} ({}) on {} ({to}) as a {:?} dependency",
                    package.name, package.dir, dependency.name, dependency.kind
                ));
            }
        }
    }
    if !untyped.is_empty() {
        return Err(format!(
            "a crate under crates/ depends on {UNTYPED_ERRORS} other than as a dev-dependency; return an error type that a caller can match on: {}",
            untyped.join("; ")
        ));
    }
    if forbidden.is_empty() {
        Ok(format!(
            "{} packages depend only on lower layers",
            workspace.packages.len()
        ))
    } else {
        Err(format!(
            "a crate depends on a higher layer, or on a crate outside crates/ other than as a dev-dependency: {}",
            forbidden.join("; ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_follow_the_layer_order() {
        let table = [
            ("crates/data/a", "crates/wire/b", Kind::Normal, true),
            ("crates/wire/a", "crates/data/b", Kind::Normal, false),
            ("crates/wire/a", "crates/data/b", Kind::Dev, false),
            ("crates/base/math/a", "crates/wire/b", Kind::Dev, false),
            ("crates/rules/a", "crates/rules/b", Kind::Normal, true),
            ("crates/vanilla/a", "crates/engine/b", Kind::Normal, true),
            ("crates/engine/a", "crates/vanilla/b", Kind::Dev, false),
            ("crates/render/a", "crates/rules/b", Kind::Normal, true),
            ("crates/render/a", "crates/network/b", Kind::Normal, false),
            ("crates/render/a", "crates/engine/b", Kind::Normal, false),
            ("crates/engine/a", "crates/render/b", Kind::Dev, false),
            ("crates/vanilla/a", "crates/render/b", Kind::Normal, false),
            ("crates/app/a", "crates/render/b", Kind::Normal, true),
            ("crates/render/a", "crates/render/b", Kind::Normal, true),
            ("crates/rules/a", "tools/b", Kind::Dev, true),
            ("crates/rules/a", "tools/b", Kind::Normal, false),
            ("crates/rules/a", "crates/app/b", Kind::Build, true),
            ("tools/a", "crates/app/b", Kind::Normal, true),
            ("tools/a", "tools/b", Kind::Normal, true),
            ("examples/a", "crates/render/b", Kind::Normal, true),
        ];
        for (from, to, kind, expected) in table {
            assert_eq!(
                allowed(from, to, kind),
                Ok(expected),
                "{from} on {to} as {kind:?}"
            );
        }
    }

    #[test]
    fn a_directory_that_is_not_a_layer_is_an_error() {
        assert!(allowed("crates/misc/a", "crates/base/b", Kind::Normal).is_err());
    }
}
