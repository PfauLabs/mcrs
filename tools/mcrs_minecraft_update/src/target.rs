use crate::crate_dirs::CrateDirs;

pub const KEYS_CRATE: &str = "mcrs_minecraft_keys";

pub const REGISTRY_KEYS: &str = "registry_keys";

pub struct Target {
    pub krate: String,
    pub key_crate: bool,
    pub definitions: String,
    pub modules: Vec<String>,
    pub statics: Vec<(u16, String)>,
}

impl Target {
    pub fn new(krate: &str, key_crate: bool) -> Self {
        Target {
            krate: krate.to_owned(),
            key_crate,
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

    pub fn tags_module(&self, module: &str) -> String {
        if self.owned() {
            format!("{module}_tag_keys")
        } else {
            format!("{module}_tags")
        }
    }

    pub fn source(&self, module: &str, dirs: &CrateDirs) -> Result<String, String> {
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

pub fn registry_file(target: &Target) -> String {
    format!(
        "use mcrs_minecraft_resource::{{ResourceLocation, rl}};\n\
         \n\
         {definitions}",
        definitions = target.definitions,
    )
}

pub fn registry_keys_file(target: &Target) -> String {
    let mut out = String::new();
    let mut statics = target.statics.clone();
    statics.sort_by_key(|&(protocol_id, _)| protocol_id);
    let imports = if statics.is_empty() {
        "Registered, RegistryKey, rl"
    } else {
        "Registered, RegistryKey, ResourceLocation, rl"
    };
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

pub fn lib_file(modules: &[String]) -> String {
    format!("{}\npub use registry::*;\n", module_lines(modules))
}

pub fn key_crate_lib_file(modules: &[String]) -> String {
    module_lines(modules)
}
