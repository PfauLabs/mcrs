use mcrs_minecraft_profile::Property;
use mcrs_minecraft_protocol::uuid::Uuid;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::fmt::Write;
use std::net::IpAddr;

pub const DEFAULT_JOIN_URL: &str = "https://sessionserver.mojang.com/session/minecraft/join";
pub const DEFAULT_HAS_JOINED_URL: &str =
    "https://sessionserver.mojang.com/session/minecraft/hasJoined";
pub const JOIN_CONTENT_TYPE: &str = "application/json; charset=utf-8";
pub const CLIENT_VERSION_HEADER: &str = "X-Client-Version";

const MAX_PROPERTIES: usize = 16;
const MAX_PROPERTY_NAME: usize = 64;
const MAX_PROPERTY_VALUE: usize = 32767;
const MAX_PROPERTY_SIGNATURE: usize = 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct JoinRequest<'a> {
    pub url: &'a str,
    pub client_version: &'a str,
    pub access_token: &'a str,
    pub profile_id: Uuid,
    pub server_hash: &'a str,
}

impl fmt::Debug for JoinRequest<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("JoinRequest")
            .field("url", &self.url)
            .field("profile_id", &self.profile_id)
            .field("server_hash", &self.server_hash)
            .finish_non_exhaustive()
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct JoinBody<'a> {
    access_token: &'a str,
    selected_profile: String,
    server_id: &'a str,
}

impl JoinRequest<'_> {
    pub fn body(&self) -> Result<String, serde_json::Error> {
        let body = JoinBody {
            access_token: self.access_token,
            selected_profile: self.profile_id.simple().to_string(),
            server_id: self.server_hash,
        };
        serde_json::to_string(&body)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HasJoinedRequest<'a> {
    pub url: &'a str,
    pub client_version: &'a str,
    pub username: &'a str,
    pub server_hash: &'a str,
    pub client_ip: Option<IpAddr>,
}

impl HasJoinedRequest<'_> {
    #[must_use]
    pub fn query_url(&self) -> String {
        let mut url = String::from(self.url);
        url.push_str("?username=");
        escape_form(self.username, &mut url);
        url.push_str("&serverId=");
        escape_form(self.server_hash, &mut url);
        if let Some(address) = self.client_ip {
            url.push_str("&ip=");
            escape_form(&address.to_string(), &mut url);
        }
        url
    }
}

fn escape_form(text: &str, out: &mut String) {
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' | b'*' | b'_' => {
                out.push(char::from(byte));
            }
            b' ' => out.push('+'),
            _ => {
                let _ = write!(out, "%{byte:02X}");
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionAnswer<'a> {
    pub status: u16,
    pub body: &'a [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotCompleted;

impl fmt::Display for NotCompleted {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("the request to the session server did not complete")
    }
}

impl core::error::Error for NotCompleted {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ErrorBody {
    error: Option<String>,
    error_message: Option<String>,
}

impl ErrorBody {
    fn parse(body: &[u8]) -> Result<Self, serde_json::Error> {
        serde_json::from_slice(body)
    }

    fn known(&self) -> Option<JoinFailure> {
        let error = self.error.as_deref()?;
        let is = |name: &str| error.eq_ignore_ascii_case(name);
        if is("ForbiddenOperationException") {
            Some(JoinFailure::InvalidSession)
        } else if is("multiplayer.access.banned") || is("FORCED_USERNAME_CHANGE") {
            Some(JoinFailure::UserBanned)
        } else if is("InsufficientPrivilegesException") {
            Some(JoinFailure::InsufficientPrivileges)
        } else {
            None
        }
    }

    fn failure(self, status: u16) -> JoinFailure {
        match self.known() {
            Some(failure) => failure,
            None => failure_of_status(status, self.error_message),
        }
    }
}

fn failure_of_status(status: u16, message: Option<String>) -> JoinFailure {
    match status {
        401 => JoinFailure::InvalidSession,
        500.. => JoinFailure::ServersUnavailable,
        _ => JoinFailure::Other(
            message.unwrap_or_else(|| format!("session server answered {status}")),
        ),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JoinFailure {
    InvalidSession,
    UserBanned,
    InsufficientPrivileges,
    ServersUnavailable,
    Other(String),
}

impl JoinFailure {
    #[must_use]
    pub fn argument(&self) -> &str {
        match self {
            Self::InvalidSession => "disconnect.loginFailedInfo.invalidSession",
            Self::UserBanned => "disconnect.loginFailedInfo.userBanned",
            Self::InsufficientPrivileges => "disconnect.loginFailedInfo.insufficientPrivileges",
            Self::ServersUnavailable => "disconnect.loginFailedInfo.serversUnavailable",
            Self::Other(text) => text,
        }
    }
}

pub fn classify_join(answer: Result<SessionAnswer<'_>, NotCompleted>) -> Result<(), JoinFailure> {
    let Ok(answer) = answer else {
        return Err(JoinFailure::ServersUnavailable);
    };
    if answer.status < 400 {
        return Ok(());
    }
    Err(match ErrorBody::parse(answer.body) {
        Ok(body) => body.failure(answer.status),
        Err(error) => failure_of_status(
            answer.status,
            Some(format!(
                "session server answered {}: {error}",
                answer.status
            )),
        ),
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedProfile {
    pub id: Uuid,
    pub properties: Vec<Property>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HasJoinedClass {
    Verified(VerifiedProfile),
    NotVerified,
    Unavailable,
}

#[derive(Deserialize)]
struct HasJoinedBody {
    id: Option<String>,
    #[serde(default)]
    properties: Vec<Property>,
}

pub fn classify_has_joined(answer: Result<SessionAnswer<'_>, NotCompleted>) -> HasJoinedClass {
    let Ok(answer) = answer else {
        return HasJoinedClass::Unavailable;
    };
    if answer.status >= 400 {
        return if ErrorBody::parse(answer.body).is_ok_and(|body| body.known().is_some()) {
            HasJoinedClass::NotVerified
        } else if answer.status >= 500 {
            HasJoinedClass::Unavailable
        } else {
            HasJoinedClass::NotVerified
        };
    }
    verified_profile(answer.body).map_or(HasJoinedClass::NotVerified, HasJoinedClass::Verified)
}

fn verified_profile(body: &[u8]) -> Option<VerifiedProfile> {
    let body: HasJoinedBody = serde_json::from_slice(body).ok()?;
    let id = body.id?;
    if !matches!(id.len(), 32 | 36) {
        return None;
    }
    let id = Uuid::parse_str(&id).ok()?;
    fits_login_finished(&body.properties).then_some(VerifiedProfile {
        id,
        properties: body.properties,
    })
}

fn fits_login_finished(properties: &[Property]) -> bool {
    let within = |text: &str, limit: usize| text.encode_utf16().count() <= limit;
    properties.len() <= MAX_PROPERTIES
        && properties.iter().all(|property| {
            within(&property.name, MAX_PROPERTY_NAME)
                && within(&property.value, MAX_PROPERTY_VALUE)
                && property
                    .signature
                    .as_deref()
                    .is_none_or(|signature| within(signature, MAX_PROPERTY_SIGNATURE))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "11223344556677889900aabbccddeeff";

    fn answer(status: u16, body: &str) -> Result<SessionAnswer<'_>, NotCompleted> {
        Ok(SessionAnswer {
            status,
            body: body.as_bytes(),
        })
    }

    fn error(name: &str) -> String {
        format!(r#"{{"error":"{name}","errorMessage":"text"}}"#)
    }

    fn property(name: &str, value: &str) -> String {
        format!(r#"{{"name":"{name}","value":"{value}","signature":"sig"}}"#)
    }

    #[test]
    fn join_failures_follow_the_rows_in_order() {
        use JoinFailure::*;
        let not_json = ErrorBody::parse(b"not json")
            .err()
            .map(|error| error.to_string());
        let not_json = not_json.unwrap_or_default();
        let cases = [
            (204, String::new(), None),
            (399, "garbage".to_owned(), None),
            (
                403,
                error("forbiddenoperationexception"),
                Some(InvalidSession),
            ),
            (400, error("multiplayer.access.banned"), Some(UserBanned)),
            (400, error("FORCED_USERNAME_CHANGE"), Some(UserBanned)),
            (
                403,
                error("InsufficientPrivilegesException"),
                Some(InsufficientPrivileges),
            ),
            (401, String::new(), Some(InvalidSession)),
            (503, error("Other"), Some(ServersUnavailable)),
            (429, error("Other"), Some(Other("text".to_owned()))),
            (
                404,
                "not json".to_owned(),
                Some(Other(format!("session server answered 404: {not_json}"))),
            ),
        ];
        for (status, body, expected) in cases {
            assert_eq!(
                classify_join(answer(status, &body)).err(),
                expected,
                "{status} {body}"
            );
        }
        assert_eq!(classify_join(Err(NotCompleted)), Err(ServersUnavailable));
    }

    #[test]
    fn has_joined_classes_follow_the_rows_in_order() {
        let with = |properties: String| format!(r#"{{"id":"{ID}","properties":[{properties}]}}"#);
        let cases = [
            (200, format!(r#"{{"id":"{ID}"}}"#), true),
            (
                200,
                r#"{"id":"11223344-5566-7788-9900-aabbccddeeff"}"#.to_owned(),
                true,
            ),
            (200, with(property("textures", "x")), true),
            (200, with(vec![property("p", "v"); 16].join(",")), true),
            (200, with(vec![property("p", "v"); 17].join(",")), false),
            (200, with(property("p", &"v".repeat(32768))), false),
            (204, String::new(), false),
            (200, r#"{"id":"nope"}"#.to_owned(), false),
            (200, "{}".to_owned(), false),
        ];
        for (status, body, verified) in cases {
            let class = classify_has_joined(answer(status, &body));
            assert_eq!(
                matches!(class, HasJoinedClass::Verified(_)),
                verified,
                "{status} {body}"
            );
            if !verified {
                assert_eq!(class, HasJoinedClass::NotVerified);
            }
        }
        for (status, body, expected) in [
            (500, String::new(), HasJoinedClass::Unavailable),
            (
                503,
                error("ForbiddenOperationException"),
                HasJoinedClass::NotVerified,
            ),
            (404, String::new(), HasJoinedClass::NotVerified),
        ] {
            assert_eq!(classify_has_joined(answer(status, &body)), expected);
        }
        assert_eq!(
            classify_has_joined(Err(NotCompleted)),
            HasJoinedClass::Unavailable
        );
    }

    #[test]
    fn a_verified_profile_carries_the_id_and_the_properties() {
        let body = format!(
            r#"{{"id":"{ID}","name":"ignored","properties":[{{"name":"textures","value":"x"}}]}}"#
        );
        let HasJoinedClass::Verified(profile) = classify_has_joined(answer(200, &body)) else {
            panic!("expected a verified profile");
        };
        assert_eq!(profile.id, Uuid::parse_str(ID).unwrap());
        assert_eq!(
            profile.properties,
            vec![Property {
                name: "textures".to_owned(),
                value: "x".to_owned(),
                signature: None,
            }]
        );
    }

    #[test]
    fn the_join_body_has_three_members_and_the_token_stays_out_of_debug() {
        let request = JoinRequest {
            url: DEFAULT_JOIN_URL,
            client_version: "26.4",
            access_token: "secret-token",
            profile_id: Uuid::parse_str(ID).unwrap(),
            server_hash: "-7c9d5b",
        };
        assert_eq!(
            request.body().unwrap(),
            format!(
                r#"{{"accessToken":"secret-token","selectedProfile":"{ID}","serverId":"-7c9d5b"}}"#
            )
        );
        assert!(!format!("{request:?}").contains("secret-token"));
    }

    #[test]
    fn the_has_joined_query_uses_the_form_escape_and_the_address_only_when_given() {
        let mut request = HasJoinedRequest {
            url: DEFAULT_HAS_JOINED_URL,
            client_version: "26.4",
            username: "a b+c_é*.-",
            server_hash: "-7c9d5b",
            client_ip: None,
        };
        assert_eq!(
            request.query_url(),
            format!("{DEFAULT_HAS_JOINED_URL}?username=a+b%2Bc_%C3%A9*.-&serverId=-7c9d5b")
        );
        request.client_ip = Some("203.0.113.7".parse().unwrap());
        assert!(request.query_url().ends_with("&ip=203.0.113.7"));
    }
}
