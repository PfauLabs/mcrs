use anyhow::Context;
use anyhow::bail;
use mcrs_minecraft_dev_machine::JavaServer;
use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::BuildHasher;
use std::path::Path;
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;
use std::time::Instant;

const CONSOLE_LIMIT: Duration = Duration::from_secs(120);
const REPLY_PREFIX: &str = "System chat: ";
const NOT_SECURE_PREFIX: &str = "[Not Secure] ";

pub(crate) struct VanillaServer {
    java: JavaServer,
    nonce: u64,
    marker: u32,
}

impl VanillaServer {
    pub(crate) fn start(jar: &Path, directory: &Path, port: u16) -> anyhow::Result<Self> {
        fs::write(directory.join("eula.txt"), "eula=true\n")?;
        let properties = format!(
            "online-mode=false\nserver-ip=127.0.0.1\nserver-port={port}\n\
             level-type=minecraft\\:flat\ngenerate-structures=false\nspawn-protection=0\n\
             view-distance=2\nsimulation-distance=2\nenforce-secure-profile=false\n\
             enable-rcon=false\nenable-query=false\nwhite-list=false\n"
        );
        fs::write(directory.join("server.properties"), properties)?;
        Ok(Self {
            java: JavaServer::start(jar, directory).context("could not start the server")?,
            nonce: RandomState::new().hash_one(std::process::id()),
            marker: 0,
        })
    }

    pub(crate) fn echo(&self) {
        self.java.echo();
    }

    pub(crate) fn console(&mut self, lines: &[String]) -> anyhow::Result<Vec<String>> {
        self.console_before(lines, Instant::now() + CONSOLE_LIMIT)
    }

    pub(crate) fn console_before(
        &mut self,
        lines: &[String],
        deadline: Instant,
    ) -> anyhow::Result<Vec<String>> {
        anyhow::ensure!(
            Instant::now() < deadline,
            "console deadline already expired"
        );
        self.marker += 1;
        let start_marker = format!("mcrs-probe-{:016x}-start-{}", self.nonce, self.marker);
        let end_marker = format!("mcrs-probe-{:016x}-end-{}", self.nonce, self.marker);
        self.java.run(&format!("say {start_marker}"))?;
        for line in lines {
            self.java.run(line)?;
        }
        self.java.run(&format!("say {end_marker}"))?;
        let mut started = false;
        let mut replies = Vec::new();
        while Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let line = match self.java.line_within(remaining) {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    bail!("the server ended before it printed `{end_marker}`")
                }
            };
            if Instant::now() >= deadline {
                break;
            }
            println!("server: {line}");
            if !started {
                if matches_say_marker(&line, &start_marker) {
                    started = true;
                }
                continue;
            }
            if matches_say_marker(&line, &end_marker) {
                return Ok(replies);
            }
            if let Some(reply) = console_message(&line) {
                replies.push(reply.to_owned());
            }
        }
        bail!("the server did not print `{end_marker}` before the console deadline")
    }

    pub(crate) fn stop(mut self) -> anyhow::Result<()> {
        Ok(self.java.stop()?)
    }

    pub(crate) fn restart(
        &mut self,
        jar: &Path,
        directory: &Path,
        port: u16,
    ) -> anyhow::Result<()> {
        self.java.stop()?;
        self.echo();
        *self = Self::start(jar, directory, port)?;
        Ok(())
    }
}

fn console_message(line: &str) -> Option<&str> {
    if let Some((_, reply)) = line.split_once(REPLY_PREFIX) {
        return Some(reply);
    }
    let (_, body) = line.split_once("]: ")?;
    body.starts_with(NOT_SECURE_PREFIX).then_some(body)
}

fn matches_say_marker(line: &str, marker: &str) -> bool {
    let Some((_, body)) = line.split_once("]: ") else {
        return false;
    };
    body.strip_prefix(NOT_SECURE_PREFIX)
        .unwrap_or(body)
        .strip_prefix("[Server] ")
        == Some(marker)
}

#[cfg(test)]
mod tests {
    use super::console_message;
    use super::matches_say_marker;

    #[test]
    fn console_message_keeps_system_and_chat_lines() {
        for (line, message) in [
            (
                "[14:00:00] [Server thread/INFO]: System chat: Kicked a: b",
                Some("Kicked a: b"),
            ),
            (
                "[14:00:00] [Server thread/INFO]: [Not Secure] * Server from console",
                Some("[Not Secure] * Server from console"),
            ),
            (
                "[14:00:00] [Server thread/INFO]: a lost connection: Disconnected",
                None,
            ),
        ] {
            assert_eq!(console_message(line), message, "{line}");
        }
    }

    #[test]
    fn matches_say_marker_requires_exact_server_payload() {
        assert!(matches_say_marker(
            "[14:00:00] [Server thread/INFO]: [Not Secure] [Server] token-1",
            "token-1"
        ));
        assert!(matches_say_marker(
            "[14:00:00] [Server thread/INFO]: [Server] token-1",
            "token-1"
        ));
        assert!(!matches_say_marker(
            "[14:00:00] [Server thread/INFO]: [Not Secure] [Server] checkpoint token-1",
            "token-1"
        ));
        assert!(!matches_say_marker(
            "[14:00:00] [Server thread/INFO]: System chat: token-1",
            "token-1"
        ));
    }
}
