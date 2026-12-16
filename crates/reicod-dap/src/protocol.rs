//! The wire format: `Content-Length: N\r\n\r\n` followed by N bytes of JSON.

use serde_json::Value;

pub fn encode(message: &Value) -> Vec<u8> {
    let body = message.to_string();
    let mut out = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    out.extend_from_slice(body.as_bytes());
    out
}

/// Collects bytes as they arrive and hands out whole messages.
#[derive(Default)]
pub struct Decoder {
    buffer: Vec<u8>,
}

impl Decoder {
    pub fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
    }

    /// The next complete message, if one has arrived. A message that isn't
    /// JSON is an error, and is skipped.
    pub fn next_message(&mut self) -> Option<Result<Value, String>> {
        let header_end = find(&self.buffer, b"\r\n\r\n")?;
        let header = String::from_utf8_lossy(&self.buffer[..header_end]).into_owned();
        let length = header.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.trim()
                .eq_ignore_ascii_case("Content-Length")
                .then(|| value.trim().parse::<usize>().ok())?
        });
        let Some(length) = length else {
            // a header without a length: drop it and carry on
            self.buffer.drain(..header_end + 4);
            return Some(Err(format!("no Content-Length in {header:?}")));
        };
        let start = header_end + 4;
        if self.buffer.len() < start + length {
            return None;
        }
        let body: Vec<u8> = self.buffer.drain(..start + length).skip(start).collect();
        Some(serde_json::from_slice(&body).map_err(|err| err.to_string()))
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn round_trip_in_pieces() {
        let a = json!({"seq": 1, "type": "event", "event": "initialized"});
        let b =
            json!({"seq": 2, "type": "event", "event": "output", "body": {"output": "привет\n"}});
        let mut bytes = encode(&a);
        bytes.extend(encode(&b));

        let mut decoder = Decoder::default();
        let mut got = Vec::new();
        // a byte at a time, the worst case for a stream
        for byte in bytes {
            decoder.push(&[byte]);
            while let Some(message) = decoder.next_message() {
                got.push(message.unwrap());
            }
        }
        assert_eq!(got, [a, b]);
    }

    #[test]
    fn skips_a_bad_header() {
        let mut decoder = Decoder::default();
        decoder.push(b"Hello: x\r\n\r\n");
        decoder.push(&encode(&json!({"ok": true})));
        assert!(decoder.next_message().unwrap().is_err());
        assert_eq!(
            decoder.next_message().unwrap().unwrap(),
            json!({"ok": true})
        );
        assert!(decoder.next_message().is_none());
    }
}
