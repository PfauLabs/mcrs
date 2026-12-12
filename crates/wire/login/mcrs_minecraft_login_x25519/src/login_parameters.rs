use crate::PublicKey;

#[derive(Debug, Clone, Copy)]
pub struct LoginParameters<'a> {
    pub protocol_version: u32,
    pub salt: i64,
    pub authenticate: bool,
    pub name_a: &'a str,
    pub key_a: &'a PublicKey,
    pub name_b: &'a str,
    pub key_b: &'a PublicKey,
}
