#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a struct with `#[data_value]`, so `deny_unknown_fields` cannot hold beside it",
    note = "a flattened enum takes every field that is left"
)]
pub trait DeclaresFields {}
