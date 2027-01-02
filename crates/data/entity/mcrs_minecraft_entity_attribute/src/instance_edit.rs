use mcrs_minecraft_resource::ResourceLocationBuf;

use crate::instance_modifier::InstanceModifier;

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum InstanceEdit {
    SetBase(f64),
    Put(InstanceModifier),
    Remove(ResourceLocationBuf),
}
