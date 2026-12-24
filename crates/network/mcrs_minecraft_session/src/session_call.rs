use crate::services_keys_call::{ServicesKeysFailure, read_services_keys};
use crate::session::{
    CLIENT_VERSION_HEADER, HasJoinedClass, HasJoinedRequest, JOIN_CONTENT_TYPE, JoinFailure,
    JoinRequest, NotCompleted, SessionAnswer, classify_has_joined, classify_join,
};
use mcrs_minecraft_profile_key::ServicesKeys;
use std::time::Duration;

const REQUEST_LIMIT: Duration = Duration::from_secs(5);
const BACKSTOP_FACTOR: u32 = 6;
const MAX_ANSWER_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct SessionCall {
    agent: ureq::Agent,
}

impl Default for SessionCall {
    fn default() -> Self {
        Self::with_limit(REQUEST_LIMIT)
    }
}

impl SessionCall {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn with_limit(limit: Duration) -> Self {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(limit.saturating_mul(BACKSTOP_FACTOR)))
            .timeout_resolve(Some(limit))
            .timeout_connect(Some(limit))
            .timeout_send_request(Some(limit))
            .timeout_send_body(Some(limit))
            .timeout_recv_response(Some(limit))
            .timeout_recv_body(Some(limit))
            .build()
            .into();
        Self { agent }
    }

    pub fn join(&self, request: &JoinRequest<'_>) -> Result<(), JoinFailure> {
        let body = request
            .body()
            .map_err(|error| JoinFailure::Other(error.to_string()))?;
        let answered = self
            .agent
            .post(request.url)
            .header("Content-Type", JOIN_CONTENT_TYPE)
            .header(CLIENT_VERSION_HEADER, request.client_version)
            .send(body)
            .map_err(|_| NotCompleted)
            .and_then(read_answer);
        classify_join(
            answered
                .as_ref()
                .map(|(status, body)| SessionAnswer {
                    status: *status,
                    body,
                })
                .map_err(|e| *e),
        )
    }

    #[must_use]
    pub fn has_joined(&self, request: &HasJoinedRequest<'_>) -> HasJoinedClass {
        let answered = self
            .agent
            .get(request.query_url())
            .header(CLIENT_VERSION_HEADER, request.client_version)
            .call()
            .map_err(|_| NotCompleted)
            .and_then(read_answer);
        classify_has_joined(
            answered
                .as_ref()
                .map(|(status, body)| SessionAnswer {
                    status: *status,
                    body,
                })
                .map_err(|e| *e),
        )
    }

    pub fn services_keys(&self, url: &str) -> Result<ServicesKeys, ServicesKeysFailure> {
        let response = self
            .agent
            .get(url)
            .call()
            .map_err(|_| ServicesKeysFailure::NotCompleted)?;
        let status = response.status().as_u16();
        if status != 200 {
            return Err(ServicesKeysFailure::Status(status));
        }
        let (_, body) = read_answer(response).map_err(|_| ServicesKeysFailure::NotCompleted)?;
        read_services_keys(&body)
    }
}

fn read_answer(response: ureq::http::Response<ureq::Body>) -> Result<(u16, Vec<u8>), NotCompleted> {
    let status = response.status().as_u16();
    let body = response
        .into_body()
        .with_config()
        .limit(MAX_ANSWER_BYTES)
        .read_to_vec()
        .map_err(|_| NotCompleted)?;
    Ok((status, body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::VerifiedProfile;
    use mcrs_minecraft_protocol::uuid::Uuid;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::thread::{self, JoinHandle};

    const ID: &str = "11223344556677889900aabbccddeeff";

    fn read_request(stream: &mut TcpStream) -> String {
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 1024];
        loop {
            let read = stream.read(&mut chunk).unwrap();
            bytes.extend_from_slice(&chunk[..read]);
            let text = String::from_utf8_lossy(&bytes).into_owned();
            let Some((head, body)) = text.split_once("\r\n\r\n") else {
                continue;
            };
            let length = head
                .lines()
                .find_map(|line| {
                    line.to_ascii_lowercase()
                        .strip_prefix("content-length: ")?
                        .parse()
                        .ok()
                })
                .unwrap_or(0usize);
            if body.len() >= length || read == 0 {
                return text;
            }
        }
    }

    fn stub(reply: &str) -> (String, JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let reply = reply.to_owned();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let request = read_request(&mut stream);
            stream.write_all(reply.as_bytes()).unwrap();
            request
        });
        (url, handle)
    }

    fn join_request(url: &str) -> JoinRequest<'_> {
        JoinRequest {
            url,
            client_version: "26.4",
            access_token: "token",
            profile_id: Uuid::parse_str(ID).unwrap(),
            server_hash: "hash",
        }
    }

    #[test]
    fn a_join_posts_the_json_body_with_both_headers() {
        let (url, handle) = stub("HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
        assert_eq!(SessionCall::new().join(&join_request(&url)), Ok(()));
        let request = handle.join().unwrap().to_ascii_lowercase();
        assert!(request.starts_with("post / http/1.1"));
        assert!(request.contains("content-type: application/json; charset=utf-8"));
        assert!(request.contains("x-client-version: 26.4"));
        assert!(request.ends_with(&format!(
            r#"{{"accesstoken":"token","selectedprofile":"{ID}","serverid":"hash"}}"#
        )));
    }

    #[test]
    fn a_refused_join_is_classified_by_its_status() {
        let (url, handle) =
            stub("HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        assert_eq!(
            SessionCall::new().join(&join_request(&url)),
            Err(JoinFailure::InvalidSession)
        );
        handle.join().unwrap();
    }

    #[test]
    fn has_joined_sends_a_get_with_the_query_and_reads_the_profile() {
        const BODY: &str = r#"{"id":"11223344556677889900aabbccddeeff"}"#;
        let reply = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{BODY}",
            BODY.len()
        );
        let (url, handle) = stub(&reply);
        let request = HasJoinedRequest {
            url: &url,
            client_version: "26.4",
            username: "Steve",
            server_hash: "hash",
            client_ip: None,
        };
        assert_eq!(
            SessionCall::new().has_joined(&request),
            HasJoinedClass::Verified(VerifiedProfile {
                id: Uuid::parse_str(ID).unwrap(),
                properties: Vec::new(),
            })
        );
        let sent = handle.join().unwrap();
        assert!(sent.starts_with("GET /?username=Steve&serverId=hash HTTP/1.1"));
        assert!(sent.to_ascii_lowercase().contains("x-client-version: 26.4"));
    }

    #[test]
    fn a_connection_that_closes_or_stalls_did_not_complete_and_is_not_retried() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            read_request(&mut stream);
            thread::sleep(Duration::from_millis(250));
            listener.set_nonblocking(true).unwrap();
            listener.accept().is_ok()
        });
        let call = SessionCall::with_limit(Duration::from_millis(100));
        assert_eq!(
            call.join(&join_request(&url)),
            Err(JoinFailure::ServersUnavailable)
        );
        assert!(!handle.join().unwrap(), "a second connection means a retry");
    }
}
