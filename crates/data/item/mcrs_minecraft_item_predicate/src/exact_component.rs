use alloc::boxed::Box;
use alloc::vec::Vec;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_shape::NameLookup;
use mcrs_minecraft_item_stack_saved::read_saved_bytes;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;

use crate::component_holder::ComponentHolder;
use crate::item_predicate_issue::ItemPredicateIssue;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ExactComponent {
    Bytes {
        component: ComponentType,
        bytes: Box<[u8]>,
    },
    Unmodeled,
}

impl ExactComponent {
    pub(crate) fn bake_bytes<L: NameLookup>(
        kind: DataComponentType,
        saved: &NbtTag,
        names: &L,
    ) -> Result<Self, ItemPredicateIssue> {
        let component = ComponentType(kind.id().number());
        let mut bytes = Vec::new();
        match read_saved_bytes(component, saved, names, &mut bytes) {
            Ok(Some(_)) => Ok(Self::Bytes {
                component,
                bytes: bytes.into_boxed_slice(),
            }),
            Ok(None) => Ok(Self::Unmodeled),
            Err(_) => Err(ItemPredicateIssue::UnreadableComponent),
        }
    }

    pub(crate) fn matches(&self, holder: ComponentHolder<'_>) -> bool {
        match self {
            Self::Bytes { component, bytes } => holder.has_equal_bytes(*component, bytes),
            Self::Unmodeled => false,
        }
    }
}
