use uuid::Uuid;

#[must_use]
pub fn read_profile_id(text: &str) -> Option<Uuid> {
    matches!(text.len(), 32 | 36)
        .then(|| Uuid::try_parse(text).ok())
        .flatten()
}
