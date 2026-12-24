#[diagnostic::on_unimplemented(
    message = "`{Self}` can take fields that it does not declare",
    note = "only a struct with `#[data_value]`, whose flattened fields are such structs too, declares each field that it takes",
    note = "each flattened field beside `deny_unknown_fields`, and each one before another flattened field, must be such a struct"
)]
pub trait DeclaresFields {}
