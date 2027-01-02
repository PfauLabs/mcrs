use crate::density_function::Df;
use mcrs_minecraft_resource::{ResourceLocation, ResourceLocationBuf};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0} is defined twice")]
pub struct DefinedTwice(pub ResourceLocationBuf);

#[derive(Debug, Default)]
pub struct Functions(pub BTreeMap<ResourceLocationBuf, Df>);

impl Functions {
    pub fn define(
        &mut self,
        name: ResourceLocation<'static>,
        function: Df,
    ) -> Result<Df, DefinedTwice> {
        match self.0.insert(name.into(), function) {
            None => Ok(Df::reference(name)),
            Some(_) => Err(DefinedTwice(name.into())),
        }
    }
}
