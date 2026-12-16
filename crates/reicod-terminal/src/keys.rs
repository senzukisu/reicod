//! Key presses -> bytes for the shell (xterm encoding).

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

/// A key by its GPUI name ("enter", "up", "f5", "a"), plus the text it types, if any.
#[derive(Debug, Clone, Copy)]
pub struct Key<'a> {
    pub name: &'a str,
    pub text: Option<&'a str>,
    pub modifiers: Modifiers,
}

/// Bytes to send for a key, or `None` if the key means nothing to a terminal.
/// `app_cursor` is the DECCKM mode some programs (vim, less) switch on.
pub fn encode(key: Key, app_cursor: bool) -> Option<Vec<u8>> {
    let m = key.modifiers;
    // xterm modifier parameter: 1 + shift + 2*alt + 4*ctrl
    let param = 1 + m.shift as u8 + 2 * m.alt as u8 + 4 * m.ctrl as u8;

    let csi = |end: &str| -> Vec<u8> {
        if param > 1 {
            format!("\x1b[1;{param}{end}").into_bytes()
        } else if app_cursor {
            format!("\x1bO{end}").into_bytes()
        } else {
            format!("\x1b[{end}").into_bytes()
        }
    };
    let tilde = |n: u8| -> Vec<u8> {
        if param > 1 {
            format!("\x1b[{n};{param}~").into_bytes()
        } else {
            format!("\x1b[{n}~").into_bytes()
        }
    };
    let f1_4 = |end: &str| -> Vec<u8> {
        if param > 1 {
            format!("\x1b[1;{param}{end}").into_bytes()
        } else {
            format!("\x1bO{end}").into_bytes()
        }
    };

    let bytes = match key.name {
        "enter" => b"\r".to_vec(),
        "tab" if m.shift => b"\x1b[Z".to_vec(),
        "tab" => b"\t".to_vec(),
        "escape" => b"\x1b".to_vec(),
        "backspace" if m.ctrl => b"\x08".to_vec(),
        "backspace" => b"\x7f".to_vec(),
        "space" if m.ctrl => b"\0".to_vec(),
        "up" => csi("A"),
        "down" => csi("B"),
        "right" => csi("C"),
        "left" => csi("D"),
        "home" => csi("H"),
        "end" => csi("F"),
        "insert" => tilde(2),
        "delete" => tilde(3),
        "pageup" => tilde(5),
        "pagedown" => tilde(6),
        "f1" => f1_4("P"),
        "f2" => f1_4("Q"),
        "f3" => f1_4("R"),
        "f4" => f1_4("S"),
        "f5" => tilde(15),
        "f6" => tilde(17),
        "f7" => tilde(18),
        "f8" => tilde(19),
        "f9" => tilde(20),
        "f10" => tilde(21),
        "f11" => tilde(23),
        "f12" => tilde(24),
        name => {
            let mut chars = name.chars();
            let single = chars.next().filter(|_| chars.next().is_none());
            if let (true, Some(c)) = (m.ctrl, single) {
                ctrl_byte(c)?
            } else if let Some(text) = key.text.filter(|t| !t.is_empty()) {
                text.as_bytes().to_vec()
            } else if name == "space" {
                b" ".to_vec()
            } else {
                return None;
            }
            .into_iter()
            .collect()
        }
    };

    // Alt+key: ESC prefix (not for keys already carrying the modifier in CSI)
    let has_csi_modifier = param > 1 && bytes.starts_with(b"\x1b[") && bytes.len() > 3;
    if m.alt && !has_csi_modifier && !bytes.starts_with(b"\x1b") {
        let mut out = vec![0x1b];
        out.extend(bytes);
        return Some(out);
    }
    Some(bytes)
}

/// Ctrl+letter and the few punctuation keys that have control codes.
fn ctrl_byte(c: char) -> Option<Vec<u8>> {
    let byte = match c.to_ascii_lowercase() {
        c @ 'a'..='z' => c as u8 - b'a' + 1,
        '@' | '2' => 0,
        '[' | '3' => 0x1b,
        '\\' | '4' => 0x1c,
        ']' | '5' => 0x1d,
        '^' | '6' => 0x1e,
        '_' | '-' | '7' => 0x1f,
        '?' | '8' => 0x7f,
        _ => return None,
    };
    Some(vec![byte])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str, text: Option<&str>, ctrl: bool, alt: bool, shift: bool) -> Option<Vec<u8>> {
        encode(
            Key {
                name,
                text,
                modifiers: Modifiers { ctrl, alt, shift },
            },
            false,
        )
    }

    #[test]
    fn plain_text_and_specials() {
        assert_eq!(key("a", Some("a"), false, false, false).unwrap(), b"a");
        assert_eq!(key("a", Some("A"), false, false, true).unwrap(), b"A");
        assert_eq!(
            key("ф", Some("ф"), false, false, false).unwrap(),
            "ф".as_bytes()
        );
        assert_eq!(key("enter", None, false, false, false).unwrap(), b"\r");
        assert_eq!(
            key("backspace", None, false, false, false).unwrap(),
            b"\x7f"
        );
        assert_eq!(key("tab", None, false, false, true).unwrap(), b"\x1b[Z");
        assert_eq!(key("space", None, false, false, false).unwrap(), b" ");
        assert_eq!(key("shift", None, false, false, true), None);
    }

    #[test]
    fn ctrl_and_alt() {
        assert_eq!(key("c", None, true, false, false).unwrap(), b"\x03");
        assert_eq!(key("[", None, true, false, false).unwrap(), b"\x1b");
        assert_eq!(key("b", Some("b"), false, true, false).unwrap(), b"\x1bb");
    }

    #[test]
    fn cursor_keys() {
        assert_eq!(key("up", None, false, false, false).unwrap(), b"\x1b[A");
        assert_eq!(
            key("right", None, true, false, false).unwrap(),
            b"\x1b[1;5C"
        );
        assert_eq!(
            key("delete", None, false, false, false).unwrap(),
            b"\x1b[3~"
        );
        assert_eq!(key("f5", None, false, false, true).unwrap(), b"\x1b[15;2~");
        assert_eq!(key("f1", None, false, false, false).unwrap(), b"\x1bOP");
        let app = Key {
            name: "up",
            text: None,
            modifiers: Modifiers::default(),
        };
        assert_eq!(encode(app, true).unwrap(), b"\x1bOA");
    }
}
