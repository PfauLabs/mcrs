use core::hash::Hash;
use core::hash::Hasher;

use uuid::Uuid;

use crate::property::same_groups;
use crate::{PlayerName, Property};

#[derive(Clone, Debug)]
pub struct GameProfileValue {
    pub id: Uuid,
    pub name: PlayerName,
    pub properties: Vec<Property>,
}

impl PartialEq for GameProfileValue {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.name == other.name
            && same_groups(&self.properties, &other.properties)
    }
}

impl Eq for GameProfileValue {}

impl Hash for GameProfileValue {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
        self.name.hash(state);
        self.properties.len().hash(state);
    }
}

#[derive(Clone, Debug)]
pub enum ProfileIdentity {
    Full(GameProfileValue),
    Partial {
        name: Option<PlayerName>,
        id: Option<Uuid>,
        properties: Vec<Property>,
    },
}

impl PartialEq for ProfileIdentity {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Full(left), Self::Full(right)) => left == right,
            (
                Self::Partial {
                    name,
                    id,
                    properties,
                },
                Self::Partial {
                    name: other_name,
                    id: other_id,
                    properties: other_properties,
                },
            ) => name == other_name && id == other_id && same_groups(properties, other_properties),
            _ => false,
        }
    }
}

impl Eq for ProfileIdentity {}

impl Hash for ProfileIdentity {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Self::Full(profile) => profile.hash(state),
            Self::Partial {
                name,
                id,
                properties,
            } => {
                name.hash(state);
                id.hash(state);
                properties.len().hash(state);
            }
        }
    }
}
