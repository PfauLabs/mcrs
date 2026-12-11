use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::RootId;
use mcrs_minecraft_item_shape::shapes::WRITTEN_BOOK_PAGE_ROOT;
use mcrs_minecraft_text::Text;

const MAX_UNITS: usize = 32767;
const ESCAPED_SEPARATORS: [char; 2] = ['\u{2028}', '\u{2029}'];
const ESCAPE_EXTRA_UNITS: usize = 5;

pub(crate) fn within_page_bound(text: &Text) -> bool {
    let Ok(json) = serde_json::to_string(text) else {
        return false;
    };
    let separators = json
        .chars()
        .filter(|character| ESCAPED_SEPARATORS.contains(character))
        .count();
    let units = json
        .encode_utf16()
        .count()
        .saturating_add(separators.saturating_mul(ESCAPE_EXTRA_UNITS));
    units <= MAX_UNITS
}

pub(crate) fn has_pages(root: RootId) -> bool {
    root == WRITTEN_BOOK_PAGE_ROOT
        || root
            == RootId::Component(ComponentType(
                DataComponentType::WrittenBookContent.id().number(),
            ))
}
