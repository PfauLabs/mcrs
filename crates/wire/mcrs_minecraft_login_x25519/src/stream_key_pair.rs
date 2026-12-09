use mcrs_minecraft_cipher::StreamKey;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamKeyPair {
    pub server_to_client: StreamKey,
    pub client_to_server: StreamKey,
}
