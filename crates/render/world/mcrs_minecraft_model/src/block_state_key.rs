use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block::definition::schema::PropertyValue;
use mcrs_voxel::BlockStateId;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct BlockStateKey {
    pub name: String,
    pub props: Vec<(String, String)>,
}

impl BlockStateKey {
    pub fn pairs(&self) -> Vec<(&str, &str)> {
        self.props
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect()
    }

    pub fn label(&self) -> String {
        if self.props.is_empty() {
            return self.name.clone();
        }
        let props: Vec<String> = self
            .props
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect();
        format!("{}[{}]", self.name, props.join(","))
    }
}

pub fn state_key(definitions: &BlockDefinitions, state: BlockStateId) -> Option<BlockStateKey> {
    let block = definitions.owner(state)?;
    let props = block
        .properties
        .0
        .iter()
        .filter_map(|property| {
            let value = block.value_of(state, &property.name)?;
            Some((property.name.to_string(), render(value)))
        })
        .collect();
    Some(BlockStateKey {
        name: block.identifier.as_str().to_owned(),
        props,
    })
}

fn render(value: &PropertyValue) -> String {
    match value {
        PropertyValue::Str(text) => text.to_string(),
        PropertyValue::Int(number) => number.to_string(),
        PropertyValue::Bool(flag) => flag.to_string(),
    }
}
