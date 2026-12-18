use crate::crate_dirs::CrateDirs;
use crate::error::KeysError;

pub(crate) const KEYS_CRATE: &str = "mcrs_minecraft_keys";

pub const CATALOG_CRATE: &str = "mcrs_minecraft_registry_catalog";

pub(crate) const REGISTRY_KEYS: &str = "registry_keys";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CrateKind {
    Plain,
    Key,
}

pub(crate) struct Target {
    pub krate: String,
    pub kind: CrateKind,
    pub definitions: String,
    pub modules: Vec<String>,
    pub statics: Vec<(u16, String)>,
}

impl Target {
    pub fn new(krate: &str, kind: CrateKind) -> Self {
        Target {
            krate: krate.to_owned(),
            kind,
            definitions: String::new(),
            modules: Vec::new(),
            statics: Vec::new(),
        }
    }

    pub fn owned(&self) -> bool {
        self.krate != KEYS_CRATE
    }

    pub fn entries_module(&self, module: &str) -> String {
        if self.owned() {
            format!("{module}_keys")
        } else {
            module.to_owned()
        }
    }

    pub fn source(&self, module: &str, dirs: &CrateDirs) -> Result<String, KeysError> {
        dirs.source(&self.krate, module)
    }

    pub fn path(&self, item: &str) -> String {
        format!("{}::{item}", self.krate)
    }

    pub fn key_path(&self, key: &str) -> String {
        if self.owned() {
            self.path(&format!("{REGISTRY_KEYS}::{key}"))
        } else {
            self.path(key)
        }
    }
}

pub(crate) fn registry_file(target: &Target) -> String {
    format!(
        "use mcrs_minecraft_resource::{{ResourceLocation, rl}};\n\
         \n\
         {definitions}",
        definitions = target.definitions,
    )
}

pub(crate) fn registry_keys_file(target: &Target) -> String {
    let mut out = String::new();
    let mut statics = target.statics.clone();
    statics.sort_by_key(|&(protocol_id, _)| protocol_id);
    let mut imports = Vec::new();
    if target.definitions.contains("Registered") {
        imports.extend(["Registered", "RegistryKey"]);
    }
    if target.definitions.contains("rl!(") {
        imports.push("rl");
    }
    if !statics.is_empty() {
        imports.push("ResourceLocation");
    }
    imports.sort_unstable_by_key(|name| (name.starts_with(char::is_lowercase), *name));
    let imports = imports.join(", ");
    out.push_str(&format!(
        "use mcrs_minecraft_resource::{{{imports}}};\n\
         \n\
         {definitions}",
        definitions = target.definitions,
    ));
    if !statics.is_empty() {
        out.push_str(
            "\n\
             pub const STATIC_REGISTRIES: &[(ResourceLocation<'static>, &[ResourceLocation<'static>])] = &[\n",
        );
        for (_, line) in statics {
            out.push_str(&line);
        }
        out.push_str("];\n");
    }
    out
}

fn module_lines(modules: &[String]) -> String {
    let mut out = String::new();
    for module in modules {
        out.push_str(&format!("#[rustfmt::skip]\npub mod {module};\n"));
    }
    out
}

pub(crate) fn lib_file(modules: &[String]) -> String {
    format!("{}\npub use registry::*;\n", module_lines(modules))
}

pub(crate) fn key_crate_lib_file(modules: &[String]) -> String {
    module_lines(modules)
}
