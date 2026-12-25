use mcrs_minecraft_data_value::data_value;
use mcrs_minecraft_resource::ResourceLocationBuf;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagEntry {
    pub id: ResourceLocationBuf,
    pub tag: bool,
    pub required: bool,
}

impl serde::Serialize for TagEntry {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let reference = if self.tag {
            format!("#{}", self.id)
        } else {
            self.id.to_string()
        };
        if self.required {
            serializer.serialize_str(&reference)
        } else {
            let mut map = serializer.serialize_map(Some(2))?;
            map.serialize_entry("id", &reference)?;
            map.serialize_entry("required", &false)?;
            map.end()
        }
    }
}

fn required_by_default() -> bool {
    true
}

#[data_value]
#[derive(Deserialize)]
#[serde(untagged)]
enum RawMember {
    Plain(String),
    Full(FullMember),
}

#[derive(Deserialize)]
struct FullMember {
    id: String,
    #[serde(default = "required_by_default")]
    required: bool,
}

impl<'de> Deserialize<'de> for TagEntry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let (text, required) = match RawMember::deserialize(deserializer)? {
            RawMember::Plain(text) => (text, true),
            RawMember::Full(FullMember { id, required }) => (id, required),
        };
        let (tag, id) = match text.strip_prefix('#') {
            Some(id) => (true, id),
            None => (false, text.as_str()),
        };
        Ok(TagEntry {
            id: ResourceLocationBuf::read(id).map_err(D::Error::custom)?,
            tag,
            required,
        })
    }
}
