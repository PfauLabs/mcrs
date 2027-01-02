use std::collections::VecDeque;
use std::fs;
use std::io;
use std::io::BufRead;
use std::io::Read;
use std::io::Write;
#[cfg(unix)]
use std::os::unix::net::UnixListener;
#[cfg(unix)]
use std::os::unix::net::UnixStream;
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;
#[cfg(windows)]
use std::os::windows::io::AsRawHandle;
#[cfg(windows)]
use std::os::windows::net::UnixListener;
#[cfg(windows)]
use std::os::windows::net::UnixStream;

use bevy_ecs::prelude::*;
use bevy_log::error;
use bevy_log::info;
use bevy_log::warn;
use mcrs_minecraft_client_player::MovementInput;
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_TAG_INFO;
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::FILE_READ_ATTRIBUTES;
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::FileAttributeTagInfo;
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::GetFileInformationByHandleEx;
#[cfg(windows)]
use windows_sys::Win32::System::SystemServices::IO_REPARSE_TAG_AF_UNIX;

use crate::controlled_client::Button;
use crate::controlled_client::Chat;
use crate::controlled_client::ControlledClient;
use crate::controlled_client::Missing;
use crate::input_script::InputScript;
use crate::input_script::InputWriters;
use crate::reply::Reply;
use crate::reply::Target;
use crate::request::Request;

const MAX_LINE: usize = 4096;

const READ_CHUNK: usize = 1024;

#[derive(Resource)]
pub struct Control {
    listener: UnixListener,
    address: String,
    connection: Option<Connection>,
    refused: Option<io::ErrorKind>,
    reply: Vec<u8>,
    script: InputScript,
}

struct Connection {
    stream: UnixStream,
    received: VecDeque<u8>,
    pending: Option<Pending>,
}

enum Pending {
    Hold {
        keys: MovementInput,
        ticks_left: u32,
    },
    Attack {
        step: u32,
        ticks: u32,
        attacked: Target,
    },
    Input,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Peer {
    Open,
    Closed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Line {
    Complete(Vec<u8>),
    Partial,
    TooLong,
}

impl Control {
    pub fn bind(address: &str) -> io::Result<Self> {
        let listener = bind_listener(address)?;
        info!(address, "control socket");
        Ok(Self {
            listener,
            address: address.to_owned(),
            connection: None,
            refused: None,
            reply: Vec::new(),
            script: InputScript::default(),
        })
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        if let Err(error) = remove_listener(&self.address) {
            error!(address = self.address, %error, "the control socket stays on disk");
        }
    }
}

pub(crate) fn serve(mut control: ResMut<Control>, mut client: ControlledClient) {
    let control = &mut *control;
    if control.connection.is_none() {
        let accepted = control.listener.accept().and_then(|(stream, _)| {
            stream.set_nonblocking(true)?;
            Ok(stream)
        });
        let stream = match accepted {
            Ok(stream) => stream,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return,
            Err(error) => {
                if control.refused.replace(error.kind()) != Some(error.kind()) {
                    warn!(%error, "a control connection was not accepted");
                }
                return;
            }
        };
        control.refused = None;
        control.connection = Some(Connection {
            stream,
            received: VecDeque::new(),
            pending: None,
        });
    }
    let Some(connection) = control.connection.as_mut() else {
        return;
    };
    if !matches!(
        step(
            connection,
            &mut client,
            &mut control.script,
            &mut control.reply
        ),
        Ok(Peer::Open)
    ) {
        client.release();
        control.connection = None;
    }
}

pub(crate) fn inject(mut control: ResMut<Control>, mut writers: InputWriters) {
    control.script.step(&mut writers);
}

pub(crate) fn has_input(control: Option<Res<Control>>) -> bool {
    control.is_some_and(|control| !control.script.is_done())
}

struct Output<'a> {
    stream: &'a mut UnixStream,
    reply: &'a mut Vec<u8>,
}

impl Output<'_> {
    fn send(&mut self, value: &Reply) -> io::Result<()> {
        self.reply.clear();
        serde_json::to_writer(&mut *self.reply, value).map_err(io::Error::other)?;
        self.reply.push(b'\n');
        self.stream.write_all(self.reply)
    }

    fn fail(&mut self, error: &str) -> io::Result<()> {
        self.send(&Reply::Error(error.to_owned()))
    }
}

fn step(
    connection: &mut Connection,
    client: &mut ControlledClient,
    script: &mut InputScript,
    reply: &mut Vec<u8>,
) -> io::Result<Peer> {
    let peer = read_available(&mut connection.stream, &mut connection.received)?;
    let mut output = Output {
        stream: &mut connection.stream,
        reply,
    };
    if let Some(pending) = connection.pending.take() {
        connection.pending = advance(pending, client, script, &mut output)?;
        return Ok(Peer::Open);
    }
    match take_line(&mut connection.received)? {
        Line::Complete(line) => {
            match core::str::from_utf8(&line) {
                Ok(line) => connection.pending = handle(line, client, script, &mut output)?,
                Err(_) => output.fail("the request is not UTF-8")?,
            }
            Ok(Peer::Open)
        }
        Line::TooLong => {
            output.fail("the request line is too long")?;
            Err(io::ErrorKind::InvalidData.into())
        }
        Line::Partial => Ok(peer),
    }
}

fn take_line(received: &mut VecDeque<u8>) -> io::Result<Line> {
    Ok(match received.iter().position(|byte| *byte == b'\n') {
        Some(end) if end <= MAX_LINE => {
            let mut line = Vec::with_capacity(end.saturating_add(1));
            received.read_until(b'\n', &mut line)?;
            line.pop_if(|last| *last == b'\n');
            Line::Complete(line)
        }
        Some(_) => Line::TooLong,
        None if received.len() > MAX_LINE => Line::TooLong,
        None => Line::Partial,
    })
}

fn advance(
    pending: Pending,
    client: &mut ControlledClient,
    script: &InputScript,
    output: &mut Output<'_>,
) -> io::Result<Option<Pending>> {
    let next = match pending {
        Pending::Input if script.is_done() => {
            output.send(&Reply::Done)?;
            None
        }
        Pending::Input => Some(Pending::Input),
        Pending::Hold { ticks_left: 0, .. } => {
            client.hold(MovementInput::EMPTY);
            output.send(&Reply::Done)?;
            None
        }
        Pending::Hold { keys, ticks_left } => {
            client.hold(keys);
            Some(Pending::Hold {
                keys,
                ticks_left: ticks_left.saturating_sub(1),
            })
        }
        Pending::Attack {
            step,
            ticks,
            attacked,
        } if step > ticks => {
            client.press(Button::Up);
            output.send(&Reply::Attacked(attacked))?;
            None
        }
        Pending::Attack {
            step,
            ticks,
            attacked,
        } => {
            let button = match step {
                0 => Button::Up,
                1 => Button::Click,
                _ => Button::Down,
            };
            client.press(button);
            let attacked = match button {
                Button::Click => match client.target() {
                    Ok(target) => target,
                    Err(missing) => {
                        client.press(Button::Up);
                        output.fail(missing.text())?;
                        return Ok(None);
                    }
                },
                Button::Up | Button::Down => attacked,
            };
            Some(Pending::Attack {
                step: step.saturating_add(1),
                ticks,
                attacked,
            })
        }
    };
    Ok(next)
}

fn read_available(stream: &mut UnixStream, into: &mut VecDeque<u8>) -> io::Result<Peer> {
    let mut chunk = [0; READ_CHUNK];
    while into.len() <= MAX_LINE * 4 {
        match stream.read(&mut chunk) {
            Ok(0) => return Ok(Peer::Closed),
            Ok(read) => into.extend(chunk.iter().take(read)),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(Peer::Open),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(Peer::Open)
}

fn handle(
    line: &str,
    client: &mut ControlledClient,
    script: &mut InputScript,
    output: &mut Output<'_>,
) -> io::Result<Option<Pending>> {
    let request = match Request::parse(line) {
        Ok(request) => request,
        Err(error) => {
            output.fail(&error.to_string())?;
            return Ok(None);
        }
    };
    let request = if client.has_window() {
        match queue(request, script) {
            Some(request) => request,
            None => return Ok(Some(Pending::Input)),
        }
    } else {
        request
    };
    let answer = match request {
        Request::Ready => Ok(Reply::Ready(client.ready())),
        Request::Screen => client.screen().map(Reply::Screen),
        Request::Player => client.player().map(Reply::Player),
        Request::Target => client.target().map(Reply::Target),
        Request::Entities { radius } => client.entities(radius).map(Reply::Entities),
        Request::Block(pos) => client.block(pos).map(Reply::Block),
        Request::Look { yaw, pitch } => client.look(yaw, pitch).map(|()| Reply::Done),
        Request::LookAt(point) => client.look_at(point).map(|()| Reply::Done),
        Request::LookEntity(id) => client.look_at_entity(id).map(|()| Reply::Done),
        Request::Slot(slot) => client.select_slot(slot).map(|()| Reply::Done),
        Request::Chat(text) => client.send(text, Chat::Chat).map(|()| Reply::Done),
        Request::Command(line) => client.send(line, Chat::Command).map(|()| Reply::Done),
        Request::Hold { keys, ticks } => {
            return Ok(Some(Pending::Hold {
                keys,
                ticks_left: ticks,
            }));
        }
        Request::Attack { ticks } => {
            return Ok(Some(Pending::Attack {
                step: 0,
                ticks,
                attacked: Target::None,
            }));
        }
        _ => Err(Missing::Window),
    };
    output
        .send(&answer.unwrap_or_else(|missing: Missing| Reply::Error(missing.text().to_owned())))?;
    Ok(None)
}

fn queue<'a>(request: Request<'a>, script: &mut InputScript) -> Option<Request<'a>> {
    match request {
        Request::Key { chord, frames } => script.key(chord, frames),
        Request::Press(chord) => script.press(chord),
        Request::Release(chord) => script.release(chord),
        Request::Pointer(at) => script.pointer(at),
        Request::Click {
            at,
            button,
            modifier,
        } => script.click(at, button, modifier),
        Request::Scroll(notches) => script.scroll(notches),
        Request::Type(text) => script.type_text(text),
        request => return Some(request),
    }
    None
}

#[cfg(unix)]
fn is_socket(address: &str) -> io::Result<bool> {
    let file_type = fs::symlink_metadata(address)?.file_type();
    Ok(std::os::unix::fs::FileTypeExt::is_socket(&file_type))
}

#[cfg(windows)]
fn is_socket(address: &str) -> io::Result<bool> {
    let file = fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(address)?;
    let mut info = FILE_ATTRIBUTE_TAG_INFO::default();
    // SAFETY: the file is open, and `info` has the type of the class and outlives the call.
    let read = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileAttributeTagInfo,
            (&raw mut info).cast(),
            size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
        )
    };
    if read == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(info.ReparseTag == IO_REPARSE_TAG_AF_UNIX)
}

fn bind_listener(address: &str) -> io::Result<UnixListener> {
    match is_socket(address) {
        Ok(true) => {
            if UnixStream::connect(address).is_ok() {
                return Err(io::Error::new(
                    io::ErrorKind::AddrInUse,
                    "another process serves the control socket",
                ));
            }
            fs::remove_file(address)?;
        }
        Ok(false) => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "the control path holds a file that is not a socket",
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let listener = UnixListener::bind(address)?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

fn remove_listener(address: &str) -> io::Result<()> {
    match fs::remove_file(address) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_listener_replaces_a_stale_socket_and_keeps_a_file() {
        let path = std::env::temp_dir().join(format!("mcrs-control-{}", std::process::id()));
        let address = path.to_str().unwrap();
        drop(bind_listener(address).unwrap());
        assert!(path.symlink_metadata().is_ok(), "the socket is stale");
        let listener = bind_listener(address).unwrap();
        let served = bind_listener(address).unwrap_err();
        assert_eq!(served.kind(), io::ErrorKind::AddrInUse);
        drop(listener);
        remove_listener(address).unwrap();

        fs::write(&path, "text").unwrap();
        let file = bind_listener(address).unwrap_err();
        assert_eq!(file.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&path).unwrap(), "text");
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn only_the_first_line_counts_toward_the_line_limit() {
        let pipelined = "player\n".repeat(MAX_LINE);
        let oversized = "x".repeat(MAX_LINE + 1);
        let cases: [(&str, &str, Line); 5] = [
            ("one line", "ready\n", Line::Complete(b"ready".to_vec())),
            ("a partial line", "rea", Line::Partial),
            (
                "a pipelined batch over the limit",
                &pipelined,
                Line::Complete(b"player".to_vec()),
            ),
            (
                "an oversized line without its end",
                &oversized,
                Line::TooLong,
            ),
            (
                "an oversized line with its end",
                &format!("{oversized}\nready\n"),
                Line::TooLong,
            ),
        ];
        for (name, received, expected) in cases {
            let mut received = VecDeque::from(received.as_bytes().to_vec());
            assert_eq!(take_line(&mut received).unwrap(), expected, "{name}");
        }
    }

    #[test]
    fn a_scripted_key_holds_for_its_frames_and_a_chord_releases_in_reverse() {
        use bevy_app::App;
        use bevy_app::PreUpdate;
        use bevy_input::ButtonInput;
        use bevy_input::InputPlugin;
        use bevy_input::InputSystems;
        use bevy_input::keyboard::KeyCode;
        use bevy_window::CursorMoved;
        use bevy_window::PrimaryWindow;
        use bevy_window::Window;

        let address = std::env::temp_dir().join(format!("mcrs-inject-{}.sock", std::process::id()));
        let control = Control::bind(address.to_str().expect("the temp path is UTF-8"))
            .expect("the test binds a fresh socket");
        let mut app = App::new();
        app.add_plugins(InputPlugin)
            .add_message::<CursorMoved>()
            .insert_resource(control)
            .add_systems(PreUpdate, inject.before(InputSystems).run_if(has_input));
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        fn pressed(app: &mut App, line: &str, keys: &[KeyCode], frames: usize) -> Vec<Vec<bool>> {
            let request = Request::parse(line).expect("the request is valid");
            let mut control = app.world_mut().resource_mut::<Control>();
            assert!(
                queue(request, &mut control.script).is_none(),
                "{line} is an input request"
            );
            let mut held = Vec::new();
            for _ in 0..frames {
                app.update();
                let input = app.world().resource::<ButtonInput<KeyCode>>();
                held.push(keys.iter().map(|key| input.pressed(*key)).collect());
            }
            held
        }
        assert_eq!(
            pressed(&mut app, "key E 3", &[KeyCode::KeyE], 5),
            [[true], [true], [true], [false], [false]],
            "a key of 3 frames is down for 3 updates"
        );
        assert_eq!(
            pressed(
                &mut app,
                "key ShiftLeft+E 1",
                &[KeyCode::ShiftLeft, KeyCode::KeyE],
                4
            ),
            [[true, false], [true, true], [true, false], [false, false]],
            "a chord presses in order and releases in reverse"
        );
    }
}
