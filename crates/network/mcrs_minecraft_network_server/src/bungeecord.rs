use std::fmt;
use std::net::{IpAddr, Ipv6Addr};

use hmac::{Hmac, KeyInit, Mac};
use mcrs_minecraft_profile::{ProfileProperties, Property, read_profile_id};
use serde::de::value::MapAccessDeserializer;
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use sha2::Sha256;
use thiserror::Error;

use crate::forwarding::{ForwardedIdentity, ForwardingRefusal};

const FLOODGATE_PREFIX: &str = "^Floodgate^";
const TOKEN_PROPERTY: &str = "bungeeguard-token";

#[derive(Clone, Debug)]
pub enum BungeeCordTrust {
    Tokens(GuardTokens),
    Unverified,
}

impl BungeeCordTrust {
    pub(crate) fn check(
        &self,
        host: &str,
    ) -> Result<(IpAddr, ForwardedIdentity), ForwardingRefusal> {
        let HostFields {
            address,
            id,
            properties,
        } = HostFields::split(host)?;
        let mut properties = read_properties(properties).ok_or(ForwardingRefusal::Malformed)?;
        if let Self::Tokens(tokens) = self {
            let mut sent = properties
                .iter()
                .filter(|property| property.name == TOKEN_PROPERTY);
            match (sent.next(), sent.next()) {
                (Some(token), None) if tokens.accept(&token.value) => {}
                _ => return Err(ForwardingRefusal::Unverified),
            }
        }
        properties.retain(|property| property.name != TOKEN_PROPERTY);
        let address = read_address(address).ok_or(ForwardingRefusal::Malformed)?;
        let id = read_profile_id(id).ok_or(ForwardingRefusal::Malformed)?;
        let properties =
            ProfileProperties::encode(&properties).map_err(|_| ForwardingRefusal::Malformed)?;
        Ok((address, ForwardedIdentity { id, properties }))
    }
}

struct HostFields<'a> {
    address: &'a str,
    id: &'a str,
    properties: &'a str,
}

impl<'a> HostFields<'a> {
    fn split(host: &'a str) -> Result<Self, ForwardingRefusal> {
        let mut fields = host.split('\0').skip(1).peekable();
        fields.next_if(|field| field.starts_with(FLOODGATE_PREFIX));
        let (Some(address), Some(id)) = (fields.next(), fields.next()) else {
            return Err(ForwardingRefusal::NoForwardedData);
        };
        let properties = fields.next().unwrap_or_default();
        if fields.next().is_some() {
            return Err(ForwardingRefusal::Malformed);
        }
        Ok(Self {
            address,
            id,
            properties,
        })
    }
}

fn read_address(text: &str) -> Option<IpAddr> {
    let address = match text.split_once('%') {
        Some((address, _zone)) => address.parse::<Ipv6Addr>().ok()?.into(),
        None => text.parse::<IpAddr>().ok()?,
    };
    Some(address.to_canonical())
}

fn read_properties(json: &str) -> Option<Vec<Property>> {
    if json.is_empty() {
        return Some(Vec::new());
    }
    let objects: Vec<PropertyObject> = serde_json::from_str(json).ok()?;
    let properties = objects.into_iter().map(|PropertyObject(mut property)| {
        property.signature = property.signature.filter(|signature| !signature.is_empty());
        property
    });
    Some(properties.collect())
}

struct PropertyObject(Property);

impl<'de> Deserialize<'de> for PropertyObject {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Object;

        impl<'de> Visitor<'de> for Object {
            type Value = PropertyObject;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a property object")
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<PropertyObject, A::Error> {
                Property::deserialize(MapAccessDeserializer::new(map)).map(PropertyObject)
            }
        }

        deserializer.deserialize_map(Object)
    }
}

#[derive(Clone)]
pub struct GuardTokens {
    keyed: Hmac<Sha256>,
    macs: Box<[[u8; 32]]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum GuardTokensError {
    #[error("BungeeCord forwarding needs at least one BungeeGuard token")]
    NoToken,
    #[error("a BungeeGuard token is empty")]
    EmptyToken,
}

impl fmt::Debug for GuardTokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "GuardTokens({})", self.macs.len())
    }
}

impl GuardTokens {
    pub fn new(
        tokens: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<Self, GuardTokensError> {
        let key: [u8; 64] = rand::random();
        let keyed = Hmac::<Sha256>::new(&key.into());
        let macs = tokens
            .into_iter()
            .map(|token| match token.as_ref() {
                "" => Err(GuardTokensError::EmptyToken),
                token => Ok(keyed
                    .clone()
                    .chain_update(token)
                    .finalize()
                    .into_bytes()
                    .into()),
            })
            .collect::<Result<Box<[_]>, _>>()?;
        if macs.is_empty() {
            return Err(GuardTokensError::NoToken);
        }
        Ok(Self { keyed, macs })
    }

    pub(crate) fn accept(&self, sent: &str) -> bool {
        let sent = self.keyed.clone().chain_update(sent);
        self.macs.iter().fold(false, |accepted, mac| {
            accepted | sent.clone().verify_slice(mac).is_ok()
        })
    }
}

#[cfg(test)]
mod tests {
    use mcrs_minecraft_profile::Property;
    use mcrs_minecraft_protocol::uuid::{Uuid, uuid};

    use super::*;

    const TOKEN: &str = "Kq7Vw2ZrT9mXc4LbN8sYh3PdG6fJ1aQeR5uEo0WiB7tMkC2xDvH9zUnS4gApF8yL";
    const SECOND_TOKEN: &str = "second-example-token";
    const SIGNED_SKIN: &str = r#"{"name":"textures","value":"skin","signature":"signed"}"#;
    const ID: Uuid = uuid!("11111111-2222-4333-8444-555555555555");
    const A: &str = "203.0.113.7";
    const I: &str = "11111111222243338444555555555555";

    type Outcome = Result<(IpAddr, ForwardedIdentity), ForwardingRefusal>;
    const CONNECT: Outcome = Err(ForwardingRefusal::NoForwardedData);
    const UNVERIFIED: Outcome = Err(ForwardingRefusal::Unverified);
    const MALFORMED: Outcome = Err(ForwardingRefusal::Malformed);

    fn tokens() -> BungeeCordTrust {
        BungeeCordTrust::Tokens(GuardTokens::new([SECOND_TOKEN, TOKEN]).unwrap())
    }

    fn token_property(token: &str) -> String {
        format!(r#"{{"name":"bungeeguard-token","value":"{token}","signature":""}}"#)
    }

    fn textures(value: &str, signature: Option<&str>) -> Property {
        Property {
            name: "textures".to_owned(),
            value: value.to_owned(),
            signature: signature.map(str::to_owned),
        }
    }

    fn client(address: &str, properties: Vec<Property>) -> (IpAddr, ForwardedIdentity) {
        (
            address.parse().unwrap(),
            ForwardedIdentity {
                id: ID,
                properties: ProfileProperties::encode(&properties).unwrap(),
            },
        )
    }

    fn signed_skin() -> Property {
        textures("skin", Some("signed"))
    }

    fn plain(address: &str) -> Outcome {
        Ok(client(address, Vec::new()))
    }

    #[test]
    fn fwd_use_001_the_worked_example_forwards_its_player() {
        let host = format!(
            "mc.example.com\0203.0.113.7\011111111222243338444555555555555\0[{},{}]",
            r#"{"name":"textures","value":"c2tpbg\u003d\u003d","signature":"c2lnbmVk"}"#,
            token_property(TOKEN),
        );
        assert_eq!(
            tokens().check(&host),
            Ok(client(
                "203.0.113.7",
                vec![textures("c2tpbg==", Some("c2lnbmVk"))]
            ))
        );
    }

    fn both(result: Outcome) -> [Outcome; 2] {
        [result.clone(), result]
    }

    fn assert_outcomes(cases: impl IntoIterator<Item = (&'static str, String, [Outcome; 2])>) {
        let trusts = [tokens(), BungeeCordTrust::Unverified];
        for (case, fields, outcomes) in cases {
            let host = format!("mc.example.com{fields}");
            assert_eq!(
                trusts.each_ref().map(|trust| trust.check(&host)),
                outcomes,
                "row {case}"
            );
        }
    }

    #[test]
    fn fwd_bc_002_the_host_field_splits_into_its_fields_and_its_json() {
        let t = token_property(TOKEN);
        let start = format!("\0{A}\0{I}\0[{t}");
        let skin = r#""name":"textures","value":"skin""#;
        assert_outcomes([
            ("1", String::new(), both(CONNECT)),
            ("2", format!("\0{A}"), both(CONNECT)),
            ("3", format!("\0^Floodgate^x\0{A}"), both(CONNECT)),
            ("4", "\0FML3\0".to_owned(), [UNVERIFIED, MALFORMED]),
            ("5", format!("\0{A}\0{I}"), [UNVERIFIED, plain(A)]),
            (
                "5, empty properties",
                format!("\0{A}\0{I}\0"),
                [UNVERIFIED, plain(A)],
            ),
            ("9", format!("{start}]\0more"), both(MALFORMED)),
            ("10", format!("\0{A}\0{I}\0{t}"), both(MALFORMED)),
            ("10, open", start.clone(), both(MALFORMED)),
            (
                "11",
                format!(r#"{start},{{"name":"textures"}}]"#),
                both(MALFORMED),
            ),
            (
                "12",
                format!(r#"{start},{{{skin},"signature":1}}]"#),
                both(MALFORMED),
            ),
            (
                "20",
                format!("\0^Floodgate^x\0{A}\0{I}\0[{SIGNED_SKIN},{t}]"),
                both(Ok(client(A, vec![signed_skin()]))),
            ),
            (
                "25",
                format!(r#"{start},{{{skin},"signature":null,"extra":1}}]"#),
                both(Ok(client(A, vec![textures("skin", None)]))),
            ),
            (
                "a property that is an array",
                format!(r#"{start},["textures","skin",null]]"#),
                both(MALFORMED),
            ),
            (
                "a repeated key",
                format!(r#"{start},{{{skin},"value":"skin"}}]"#),
                both(MALFORMED),
            ),
        ]);
    }

    #[test]
    fn fwd_bc_005_only_one_property_with_a_configured_token_verifies_the_player() {
        let t = token_property(TOKEN);
        let wrong = token_property(&format!("{}l", &TOKEN[..TOKEN.len() - 1]));
        let second = token_property(SECOND_TOKEN);
        assert_outcomes([
            (
                "6",
                format!("\0{A}\0{I}\0[{SIGNED_SKIN}]"),
                [UNVERIFIED, Ok(client(A, vec![signed_skin()]))],
            ),
            (
                "7",
                format!("\0{A}\0{I}\0[{wrong}]"),
                [UNVERIFIED, plain(A)],
            ),
            (
                "8",
                format!("\0{A}\0{I}\0[{t},{t}]"),
                [UNVERIFIED, plain(A)],
            ),
            (
                "14",
                format!("\0localhost\0{I}\0[{SIGNED_SKIN}]"),
                [UNVERIFIED, MALFORMED],
            ),
            ("24", format!("\0{A}\0{I}\0[{second}]"), both(plain(A))),
            (
                "26",
                format!(
                    "\0{A}\0{I}\0[{}]",
                    t.replace("bungeeguard-token", "BungeeGuard-Token")
                ),
                [
                    UNVERIFIED,
                    Ok(client(
                        A,
                        vec![Property {
                            name: "BungeeGuard-Token".to_owned(),
                            value: TOKEN.to_owned(),
                            signature: None,
                        }],
                    )),
                ],
            ),
        ]);
    }

    #[test]
    fn fwd_bc_003_the_address_the_id_and_the_properties_obey_their_limits() {
        const V6: &str = "2001:db8::7";
        let t = token_property(TOKEN);
        let skins = |count: usize| [SIGNED_SKIN].repeat(count).join(",");
        assert_outcomes([
            ("13", format!("\0localhost\0{I}\0[{t}]"), both(MALFORMED)),
            ("15", format!("\0{A}:25565\0{I}\0[{t}]"), both(MALFORMED)),
            ("16", format!("\0{A}\01111\0[{t}]"), both(MALFORMED)),
            (
                "17",
                format!("\0{A}\0{I}\0[{t},{}]", skins(17)),
                both(MALFORMED),
            ),
            (
                "18",
                format!("\0{A}\0{I}\0[{t},{}]", skins(16)),
                both(Ok(client(A, vec![signed_skin(); 16]))),
            ),
            ("19", format!("\0{A}\0{ID}\0[{t}]"), both(plain(A))),
            (
                "21",
                format!("\02001:db8:0:0:0:0:0:7\0{I}\0[{t}]"),
                both(plain(V6)),
            ),
            ("22", format!("\0{V6}%eth0\0{I}\0[{t}]"), both(plain(V6))),
            ("23", format!("\0::ffff:{A}\0{I}\0[{t}]"), both(plain(A))),
            (
                "a signature over its limit",
                format!(
                    "\0{A}\0{I}\0[{t},{}]",
                    SIGNED_SKIN.replace("signed", &"s".repeat(1025))
                ),
                both(MALFORMED),
            ),
            (
                "an id in braces",
                format!("\0{A}\0{{{ID}}}\0[{t}]"),
                both(MALFORMED),
            ),
            (
                "an IPv4 address with a zone",
                format!("\0{A}%eth0\0{I}\0[{t}]"),
                both(MALFORMED),
            ),
        ]);
    }

    #[test]
    fn fwd_bc_005_debug_hides_the_tokens() {
        assert_eq!(format!("{:?}", tokens()), "Tokens(GuardTokens(2))");
    }

    #[test]
    fn fwd_cfg_003_no_token_or_an_empty_token_is_a_configuration_error() {
        let cases: [(&[&str], GuardTokensError); 3] = [
            (&[], GuardTokensError::NoToken),
            (&[""], GuardTokensError::EmptyToken),
            (&["first-token", ""], GuardTokensError::EmptyToken),
        ];
        for (tokens, error) in cases {
            assert_eq!(GuardTokens::new(tokens).err(), Some(error), "{tokens:?}");
        }
    }
}
