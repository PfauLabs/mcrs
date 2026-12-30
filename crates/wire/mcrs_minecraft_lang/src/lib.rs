mod deprecated_language;
mod language;
mod template;

pub use deprecated_language::{DEPRECATED_LANGUAGE, DeprecatedKeys};
pub use language::{EN_US, Language};
pub use template::{FormatError, Piece, template_pieces};
