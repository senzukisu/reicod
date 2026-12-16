//! The Discord app's local IPC: a named pipe on Windows, a Unix socket
//! elsewhere. Each frame is an opcode and a length (both u32, little endian)
//! followed by JSON.

use std::io::{self, Read, Write};

use serde_json::{json, Value};

const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;

pub fn frame(opcode: u32, payload: &Value) -> Vec<u8> {
    let body = payload.to_string();
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(&opcode.to_le_bytes());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(body.as_bytes());
    out
}

pub fn read_frame(reader: &mut impl Read) -> io::Result<(u32, Value)> {
    let mut header = [0u8; 8];
    reader.read_exact(&mut header)?;
    let opcode = u32::from_le_bytes(header[..4].try_into().unwrap());
    let len = u32::from_le_bytes(header[4..].try_into().unwrap()) as usize;
    if len > 1 << 20 {
        return Err(io::Error::other("discord: frame too big"));
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body)?;
    let value = serde_json::from_slice(&body).map_err(io::Error::other)?;
    Ok((opcode, value))
}

pub trait Stream: Read + Write + Send {}
impl<T: Read + Write + Send> Stream for T {}

pub struct Connection {
    stream: Box<dyn Stream>,
    nonce: u64,
}

impl Connection {
    /// Finds a running Discord and says hello with `client_id`.
    pub fn open(client_id: &str) -> io::Result<Self> {
        let mut last = io::Error::new(io::ErrorKind::NotFound, "Discord isn't running");
        for n in 0..10 {
            match connect(n) {
                Ok(stream) => match Self::handshake(stream, client_id) {
                    Ok(connection) => return Ok(connection),
                    Err(err) => last = err,
                },
                Err(err) => last = err,
            }
        }
        Err(last)
    }

    pub fn handshake(mut stream: Box<dyn Stream>, client_id: &str) -> io::Result<Self> {
        stream.write_all(&frame(HANDSHAKE, &json!({"v": 1, "client_id": client_id})))?;
        let (opcode, reply) = read_frame(&mut stream)?;
        if opcode == CLOSE || reply["evt"] == "ERROR" {
            return Err(io::Error::other(format!(
                "Discord refused: {}",
                reply["message"].as_str().unwrap_or("unknown error")
            )));
        }
        Ok(Self { stream, nonce: 0 })
    }

    /// Shows `activity`, or clears it with `Value::Null`.
    pub fn set_activity(&mut self, activity: Value) -> io::Result<()> {
        self.nonce += 1;
        let message = json!({
            "cmd": "SET_ACTIVITY",
            "args": {"pid": std::process::id(), "activity": activity},
            "nonce": self.nonce.to_string(),
        });
        self.stream.write_all(&frame(FRAME, &message))?;
        let (opcode, reply) = read_frame(&mut self.stream)?;
        if opcode == CLOSE {
            return Err(io::Error::new(
                io::ErrorKind::ConnectionAborted,
                "Discord closed the connection",
            ));
        }
        if reply["evt"] == "ERROR" {
            // a bad field (too long, a bad URL): log it, the connection is fine
            log::warn!("discord: {}", reply["data"]["message"]);
        }
        Ok(())
    }
}

#[cfg(windows)]
fn connect(n: u32) -> io::Result<Box<dyn Stream>> {
    let pipe = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(format!(r"\\.\pipe\discord-ipc-{n}"))?;
    Ok(Box::new(pipe))
}

#[cfg(unix)]
fn connect(n: u32) -> io::Result<Box<dyn Stream>> {
    let dirs = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .chain(["/tmp".to_owned()]);
    let mut last = io::Error::new(io::ErrorKind::NotFound, "Discord isn't running");
    for dir in dirs {
        for sub in ["", "app/com.discordapp.Discord/", "snap.discord/"] {
            match std::os::unix::net::UnixStream::connect(format!("{dir}/{sub}discord-ipc-{n}")) {
                Ok(stream) => return Ok(Box::new(stream)),
                Err(err) => last = err,
            }
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_round_trip() {
        let bytes = frame(FRAME, &json!({"cmd": "SET_ACTIVITY"}));
        assert_eq!(&bytes[..4], &1u32.to_le_bytes());
        let (opcode, value) = read_frame(&mut &bytes[..]).unwrap();
        assert_eq!(opcode, FRAME);
        assert_eq!(value["cmd"], "SET_ACTIVITY");
    }

    /// A fake Discord on the other end of two pipes.
    struct Duplex(std::io::PipeReader, std::io::PipeWriter);
    impl Read for Duplex {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.0.read(buf)
        }
    }
    impl Write for Duplex {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.1.write(buf)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.1.flush()
        }
    }

    #[test]
    fn handshake_and_activity() {
        let (from_discord, discord_out) = std::io::pipe().unwrap();
        let (mut discord_in, to_discord) = std::io::pipe().unwrap();
        let discord = std::thread::spawn(move || {
            let mut out = discord_out;
            let (op, hello) = read_frame(&mut discord_in).unwrap();
            assert_eq!((op, hello["client_id"].as_str()), (HANDSHAKE, Some("123")));
            out.write_all(&frame(FRAME, &json!({"evt": "READY"})))
                .unwrap();
            let (_, set) = read_frame(&mut discord_in).unwrap();
            out.write_all(&frame(FRAME, &json!({"evt": null, "nonce": set["nonce"]})))
                .unwrap();
            set
        });
        let mut connection =
            Connection::handshake(Box::new(Duplex(from_discord, to_discord)), "123").unwrap();
        connection
            .set_activity(json!({"details": "Editing main.rs"}))
            .unwrap();
        let sent = discord.join().unwrap();
        assert_eq!(sent["cmd"], "SET_ACTIVITY");
        assert_eq!(sent["args"]["activity"]["details"], "Editing main.rs");
    }
}

/// Says hello to the Discord running on this machine, without showing
/// anything: `REICOD_DISCORD_ID=<id> cargo test -p reicod-discord -- --ignored`
#[cfg(test)]
#[test]
#[ignore]
fn handshake_with_running_discord() {
    let id = std::env::var("REICOD_DISCORD_ID").expect("set REICOD_DISCORD_ID");
    Connection::open(&id).expect("Discord accepted the app");
}
