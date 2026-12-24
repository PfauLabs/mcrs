use mcrs_minecraft_dispatch::buffered;
use mcrs_minecraft_resource::ResourceLocationBuf;

#[buffered(untagged)]
#[derive(Debug, Clone)]
pub enum ElementFile<T> {
    Key(ResourceLocationBuf),
    Inline(Box<T>),
}
