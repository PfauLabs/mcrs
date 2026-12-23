use crate::density_function::Df;
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use std::collections::BTreeMap;

#[derive(Debug, Default)]
pub struct Functions(pub BTreeMap<ResourceLocationBuf, Df>);

impl Functions {
    pub fn define(&mut self, name: ResourceLocation<'static>, function: Df) -> Df {
        let replaced = self.0.insert(name.into(), function);
        assert!(replaced.is_none(), "{name} is defined twice");
        Df::reference(name)
    }
}
