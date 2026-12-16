//! Talks to one adapter: sends requests, matches responses to them, and
//! passes events (and the adapter's own requests) on through a channel.

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_channel::{Receiver, Sender};
use serde_json::{json, Value};

use crate::protocol::{encode, Decoder};

/// How to start an adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterCommand {
    pub program: PathBuf,
    /// `{port}` is replaced by a free port when `tcp` is set.
    pub args: Vec<String>,
    /// The adapter listens on a port instead of talking over stdin/stdout.
    pub tcp: bool,
}

#[derive(Debug, Clone)]
pub struct Response {
    pub success: bool,
    /// Why it failed.
    pub message: Option<String>,
    pub body: Value,
}

impl Response {
    pub fn into_result(self) -> Result<Value, String> {
        if self.success {
            Ok(self.body)
        } else {
            Err(self.message.unwrap_or_else(|| "request failed".to_owned()))
        }
    }
}

#[derive(Debug, Clone)]
pub struct Event {
    pub event: String,
    pub body: Value,
}

#[derive(Debug, Clone)]
pub enum Incoming {
    Event(Event),
    /// The adapter asks something of us (`runInTerminal`, …).
    Request {
        seq: i64,
        command: String,
        arguments: Value,
    },
    /// A line the adapter wrote to stderr.
    Stderr(String),
    /// The adapter went away.
    Closed,
}

type Pending = Arc<Mutex<HashMap<i64, Sender<Response>>>>;

pub struct Client {
    writer: Mutex<Box<dyn Write + Send>>,
    seq: AtomicI64,
    pending: Pending,
    child: Mutex<Option<Child>>,
}

impl Client {
    /// Starts the adapter and connects to it.
    pub fn spawn(
        command: &AdapterCommand,
        cwd: &std::path::Path,
    ) -> io::Result<(Self, Receiver<Incoming>)> {
        let port = if command.tcp {
            Some(free_port()?)
        } else {
            None
        };
        let args: Vec<String> = command
            .args
            .iter()
            .map(|a| match port {
                Some(port) => a.replace("{port}", &port.to_string()),
                None => a.clone(),
            })
            .collect();
        let mut process = Command::new(&command.program);
        process
            .args(&args)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            process.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = process.spawn()?;
        let stderr = child.stderr.take();

        let (reader, writer): (Box<dyn Read + Send>, Box<dyn Write + Send>) = match port {
            Some(port) => {
                let stream = connect(port, &mut child)?;
                (Box::new(stream.try_clone()?), Box::new(stream))
            }
            None => (
                Box::new(child.stdout.take().expect("piped")),
                Box::new(child.stdin.take().expect("piped")),
            ),
        };
        let (client, incoming) = Self::from_streams(reader, writer);
        *client.child.lock().unwrap() = Some(child);

        if let Some(stderr) = stderr {
            let tx = client_sender(&incoming);
            std::thread::spawn(move || {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    if tx.send_blocking(Incoming::Stderr(line)).is_err() {
                        break;
                    }
                }
            });
        }
        Ok((client, incoming.0))
    }

    /// A client over any pair of streams; `spawn` uses it, and so do tests.
    pub fn from_streams(
        reader: Box<dyn Read + Send>,
        writer: Box<dyn Write + Send>,
    ) -> (Self, (Receiver<Incoming>, Sender<Incoming>)) {
        let (tx, rx) = async_channel::unbounded();
        let pending: Pending = Arc::default();
        let client = Self {
            writer: Mutex::new(writer),
            seq: AtomicI64::new(1),
            pending: pending.clone(),
            child: Mutex::new(None),
        };
        let events = tx.clone();
        std::thread::spawn(move || read_loop(reader, pending, events));
        (client, (rx, tx))
    }

    /// Sends a request; the answer arrives on the returned channel.
    pub fn request(&self, command: &str, arguments: Value) -> Receiver<Response> {
        let (tx, rx) = async_channel::bounded(1);
        let seq = self.seq.fetch_add(1, Ordering::Relaxed);
        self.pending.lock().unwrap().insert(seq, tx.clone());
        let message = json!({
            "seq": seq,
            "type": "request",
            "command": command,
            "arguments": arguments,
        });
        if let Err(err) = self.write(&message) {
            self.pending.lock().unwrap().remove(&seq);
            let _ = tx.try_send(Response {
                success: false,
                message: Some(format!("{command}: {err}")),
                body: Value::Null,
            });
        }
        rx
    }

    /// Answers one of the adapter's own requests.
    pub fn respond(&self, request_seq: i64, command: &str, success: bool, body: Value) {
        let seq = self.seq.fetch_add(1, Ordering::Relaxed);
        let _ = self.write(&json!({
            "seq": seq,
            "type": "response",
            "request_seq": request_seq,
            "command": command,
            "success": success,
            "body": body,
        }));
    }

    fn write(&self, message: &Value) -> io::Result<()> {
        let mut writer = self.writer.lock().unwrap();
        writer.write_all(&encode(message))?;
        writer.flush()
    }

    /// Stops the adapter process, if we started one.
    pub fn kill(&self) {
        if let Some(mut child) = self.child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.kill();
    }
}

fn client_sender(incoming: &(Receiver<Incoming>, Sender<Incoming>)) -> Sender<Incoming> {
    incoming.1.clone()
}

fn read_loop(mut reader: Box<dyn Read + Send>, pending: Pending, events: Sender<Incoming>) {
    let mut decoder = Decoder::default();
    let mut chunk = [0u8; 8192];
    loop {
        let n = match reader.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        decoder.push(&chunk[..n]);
        while let Some(message) = decoder.next_message() {
            let message = match message {
                Ok(message) => message,
                Err(err) => {
                    log::warn!("dap: {err}");
                    continue;
                }
            };
            match message["type"].as_str() {
                Some("response") => {
                    let seq = message["request_seq"].as_i64().unwrap_or(-1);
                    if let Some(tx) = pending.lock().unwrap().remove(&seq) {
                        let _ = tx.try_send(Response {
                            success: message["success"].as_bool().unwrap_or(false),
                            message: message["message"].as_str().map(str::to_owned),
                            body: message["body"].clone(),
                        });
                    }
                }
                Some("event") => {
                    let _ = events.send_blocking(Incoming::Event(Event {
                        event: message["event"].as_str().unwrap_or_default().to_owned(),
                        body: message["body"].clone(),
                    }));
                }
                Some("request") => {
                    let _ = events.send_blocking(Incoming::Request {
                        seq: message["seq"].as_i64().unwrap_or(0),
                        command: message["command"].as_str().unwrap_or_default().to_owned(),
                        arguments: message["arguments"].clone(),
                    });
                }
                _ => {}
            }
        }
    }
    // whoever still waits gets an answer
    for (_, tx) in pending.lock().unwrap().drain() {
        let _ = tx.try_send(Response {
            success: false,
            message: Some("the debug adapter closed".to_owned()),
            body: Value::Null,
        });
    }
    let _ = events.send_blocking(Incoming::Closed);
}

fn free_port() -> io::Result<u16> {
    Ok(TcpListener::bind("127.0.0.1:0")?.local_addr()?.port())
}

/// The adapter needs a moment to start listening.
fn connect(port: u16, child: &mut Child) -> io::Result<TcpStream> {
    let mut last = None;
    for _ in 0..100 {
        match TcpStream::connect(("127.0.0.1", port)) {
            Ok(stream) => return Ok(stream),
            Err(err) => last = Some(err),
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Err(io::Error::other(format!(
                "the debug adapter exited: {status}"
            )));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(last.unwrap_or_else(|| io::Error::other("could not connect to the debug adapter")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake adapter on the other end of two pipes.
    #[test]
    fn requests_responses_and_events() {
        let (from_adapter, adapter_out) = std::io::pipe().unwrap();
        let (adapter_in, to_adapter) = std::io::pipe().unwrap();
        let (client, (incoming, _)) =
            Client::from_streams(Box::new(from_adapter), Box::new(to_adapter));

        let adapter = std::thread::spawn(move || {
            let mut adapter_in = adapter_in;
            let mut adapter_out = adapter_out;
            let mut decoder = Decoder::default();
            let mut buf = [0u8; 1024];
            let request = loop {
                let n = adapter_in.read(&mut buf).unwrap();
                decoder.push(&buf[..n]);
                if let Some(message) = decoder.next_message() {
                    break message.unwrap();
                }
            };
            assert_eq!(request["command"], "initialize");
            let seq = request["seq"].as_i64().unwrap();
            for message in [
                json!({"seq": 1, "type": "response", "request_seq": seq, "command": "initialize",
                       "success": true, "body": {"supportsConfigurationDoneRequest": true}}),
                json!({"seq": 2, "type": "event", "event": "initialized"}),
                json!({"seq": 3, "type": "request", "command": "runInTerminal", "arguments": {}}),
            ] {
                adapter_out.write_all(&encode(&message)).unwrap();
            }
            // closing the pipe ends the session
        });

        let response = client
            .request("initialize", json!({"adapterID": "test"}))
            .recv_blocking()
            .unwrap();
        assert!(response.success);
        assert_eq!(response.body["supportsConfigurationDoneRequest"], true);
        adapter.join().unwrap();

        let mut kinds = Vec::new();
        while let Ok(message) = incoming.recv_blocking() {
            match message {
                Incoming::Event(e) => kinds.push(e.event),
                Incoming::Request { command, .. } => kinds.push(command),
                Incoming::Stderr(_) => {}
                Incoming::Closed => {
                    kinds.push("closed".into());
                    break;
                }
            }
        }
        assert_eq!(kinds, ["initialized", "runInTerminal", "closed"]);

        // a request after the adapter is gone fails instead of hanging
        let late = client
            .request("threads", Value::Null)
            .recv_blocking()
            .unwrap();
        assert!(!late.success);
    }
}
