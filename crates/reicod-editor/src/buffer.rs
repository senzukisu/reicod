//! Rope-backed text buffer plus file metadata.
//!
//! Line endings are always `\n` inside; the original style (and BOM) is
//! restored on save. Positions are char indices; UTF-16 conversions exist
//! for the platform input handler.

use std::collections::VecDeque;
use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};

use ropey::Rope;

const UTF8_BOM: &str = "\u{feff}";
const MAX_LOGGED_EDITS: usize = 512;

/// An edit in bytes and (row, byte column) points, for incremental parsing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextEdit {
    pub start_byte: usize,
    pub old_end_byte: usize,
    pub new_end_byte: usize,
    pub start_point: (usize, usize),
    pub old_end_point: (usize, usize),
    pub new_end_point: (usize, usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    CrLf,
}

impl LineEnding {
    pub fn as_str(self) -> &'static str {
        match self {
            LineEnding::Lf => "\n",
            LineEnding::CrLf => "\r\n",
        }
    }

    /// Any `\r\n` in the file makes it CRLF.
    fn detect(text: &str) -> Self {
        if text.contains("\r\n") {
            LineEnding::CrLf
        } else {
            LineEnding::Lf
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum BufferError {
    #[error("не удалось прочитать файл: {0}")]
    Io(#[from] io::Error),
    #[error("файл не в кодировке UTF-8 (другие кодировки пока не поддерживаются)")]
    NotUtf8,
    #[error("у буфера нет пути для сохранения")]
    NoPath,
}

pub struct Buffer {
    rope: Rope,
    path: Option<PathBuf>,
    line_ending: LineEnding,
    has_bom: bool,
    version: u64,
    saved_version: u64,
    /// Recent edits; `edits[i]` produced version `edits_base + i + 1`.
    edits: VecDeque<TextEdit>,
    edits_base: u64,
}

impl Buffer {
    pub fn new() -> Self {
        Self::from_text("")
    }

    pub fn from_text(text: &str) -> Self {
        let has_bom = text.starts_with(UTF8_BOM);
        let text = text.strip_prefix(UTF8_BOM).unwrap_or(text);
        let line_ending = LineEnding::detect(text);
        let rope = if text.contains('\r') {
            Rope::from_str(&text.replace("\r\n", "\n"))
        } else {
            Rope::from_str(text)
        };
        Self {
            rope,
            path: None,
            line_ending,
            has_bom,
            version: 0,
            saved_version: 0,
            edits: VecDeque::new(),
            edits_base: 0,
        }
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self, BufferError> {
        let path = path.as_ref();
        let bytes = fs::read(path)?;
        let text = String::from_utf8(bytes).map_err(|_| BufferError::NotUtf8)?;
        let mut buffer = Self::from_text(&text);
        buffer.path = Some(path.to_path_buf());
        Ok(buffer)
    }

    /// The file as it is on disk now. Versions keep counting from this buffer,
    /// so nothing computed for the old text passes for the new one.
    pub fn reopen(&self) -> Result<Self, BufferError> {
        let mut buffer = Self::open(self.path.as_ref().ok_or(BufferError::NoPath)?)?;
        buffer.version = self.version + 1;
        buffer.saved_version = buffer.version;
        buffer.edits_base = buffer.version;
        Ok(buffer)
    }

    /// Writes to a temp file next to the target and renames it over,
    /// so a crash mid-write can't truncate the original.
    pub fn save(&mut self) -> Result<(), BufferError> {
        let path = self.path.clone().ok_or(BufferError::NoPath)?;
        let text = self.to_file_text();

        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let tmp = path.with_file_name(format!(".{file_name}.reicod-tmp"));
        fs::write(&tmp, text.as_bytes())?;
        // rename replaces the existing file on Windows too (MOVEFILE_REPLACE_EXISTING)
        if let Err(err) = fs::rename(&tmp, &path) {
            let _ = fs::remove_file(&tmp);
            return Err(err.into());
        }
        self.saved_version = self.version;
        Ok(())
    }

    /// Text as it will be written to disk.
    pub fn to_file_text(&self) -> String {
        let mut out = String::with_capacity(self.rope.len_bytes() + 16);
        if self.has_bom {
            out.push_str(UTF8_BOM);
        }
        for chunk in self.rope.chunks() {
            match self.line_ending {
                LineEnding::Lf => out.push_str(chunk),
                LineEnding::CrLf => out.push_str(&chunk.replace('\n', "\r\n")),
            }
        }
        out
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    /// Bumped on every edit.
    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn is_dirty(&self) -> bool {
        self.version != self.saved_version
    }

    pub fn rope(&self) -> &Rope {
        &self.rope
    }

    pub fn len_chars(&self) -> usize {
        self.rope.len_chars()
    }

    pub fn len_lines(&self) -> usize {
        self.rope.len_lines()
    }

    pub fn text(&self) -> String {
        self.rope.to_string()
    }

    pub fn slice_to_string(&self, range: Range<usize>) -> String {
        self.rope.slice(range).to_string()
    }

    pub fn char_at(&self, idx: usize) -> Option<char> {
        (idx < self.rope.len_chars()).then(|| self.rope.char(idx))
    }

    pub fn char_to_line(&self, idx: usize) -> usize {
        self.rope.char_to_line(idx)
    }

    pub fn line_to_char(&self, line: usize) -> usize {
        self.rope.line_to_char(line)
    }

    /// Line length in chars, without the trailing `\n`.
    pub fn line_len(&self, line: usize) -> usize {
        let slice = self.rope.line(line);
        let len = slice.len_chars();
        if len > 0 && slice.char(len - 1) == '\n' {
            len - 1
        } else {
            len
        }
    }

    pub fn line_text(&self, line: usize) -> String {
        let start = self.line_to_char(line);
        self.slice_to_string(start..start + self.line_len(line))
    }

    /// Replaces `range` with `text` and returns the removed text.
    pub fn replace(&mut self, range: Range<usize>, text: &str) -> String {
        let removed = self.slice_to_string(range.clone());
        // pasted text on Windows comes with \r\n
        let normalized;
        let text = if text.contains('\r') {
            normalized = text.replace("\r\n", "\n");
            normalized.as_str()
        } else {
            text
        };

        let start_byte = self.rope.char_to_byte(range.start);
        let row = self.rope.char_to_line(range.start);
        let start_point = (row, start_byte - self.rope.line_to_byte(row));

        if !range.is_empty() {
            self.rope.remove(range.clone());
        }
        if !text.is_empty() {
            self.rope.insert(range.start, text);
        }

        self.log_edit(TextEdit {
            start_byte,
            old_end_byte: start_byte + removed.len(),
            new_end_byte: start_byte + text.len(),
            start_point,
            old_end_point: advance(start_point, &removed),
            new_end_point: advance(start_point, text),
        });
        removed
    }

    fn log_edit(&mut self, edit: TextEdit) {
        self.version += 1;
        if self.edits.len() == MAX_LOGGED_EDITS {
            self.edits.pop_front();
            self.edits_base += 1;
        }
        self.edits.push_back(edit);
    }

    /// Edits made after `version`, oldest first. `None` if they are no longer
    /// logged and the caller has to start over.
    pub fn edits_since(&self, version: u64) -> Option<impl Iterator<Item = &TextEdit>> {
        let skip = version.checked_sub(self.edits_base)?;
        Some(self.edits.iter().skip(skip as usize))
    }

    // UTF-16 offsets, used by the platform input handler (IME).

    pub fn char_to_utf16(&self, idx: usize) -> usize {
        self.rope.char_to_utf16_cu(idx.min(self.len_chars()))
    }

    pub fn utf16_to_char(&self, idx: usize) -> usize {
        let max = self.rope.len_utf16_cu();
        self.rope.utf16_cu_to_char(idx.min(max))
    }

    pub fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.char_to_utf16(range.start)..self.char_to_utf16(range.end)
    }

    pub fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.utf16_to_char(range.start)..self.utf16_to_char(range.end)
    }
}

impl Default for Buffer {
    fn default() -> Self {
        Self::new()
    }
}

fn advance((row, col): (usize, usize), text: &str) -> (usize, usize) {
    match text.rfind('\n') {
        Some(last) => (row + text.matches('\n').count(), text.len() - last - 1),
        None => (row, col + text.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crlf_is_normalized_and_restored() {
        let mut b = Buffer::from_text("a\r\nб\r\n");
        assert_eq!(b.text(), "a\nб\n");
        assert_eq!(b.line_ending(), LineEnding::CrLf);
        b.replace(1..1, "x\r\ny");
        assert_eq!(b.text(), "ax\ny\nб\n");
        assert_eq!(b.to_file_text(), "ax\r\ny\r\nб\r\n");
    }

    #[test]
    fn bom_is_preserved() {
        let b = Buffer::from_text("\u{feff}hello");
        assert_eq!(b.text(), "hello");
        assert!(b.to_file_text().starts_with('\u{feff}'));
    }

    #[test]
    fn line_len_excludes_newline() {
        let b = Buffer::from_text("привет\nмир");
        assert_eq!(b.len_lines(), 2);
        assert_eq!(b.line_len(0), 6);
        assert_eq!(b.line_len(1), 3);
        assert_eq!(b.line_text(0), "привет");
    }

    #[test]
    fn utf16_conversion_handles_surrogates() {
        // 😀 is one char but two UTF-16 units
        let b = Buffer::from_text("a😀b");
        assert_eq!(b.char_to_utf16(2), 3);
        assert_eq!(b.utf16_to_char(3), 2);
        assert_eq!(b.range_to_utf16(&(0..3)), 0..4);
    }

    #[test]
    fn dirty_flag_and_save_roundtrip() {
        let dir = std::env::temp_dir().join(format!("reicod-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("file.txt");
        std::fs::write(&path, "один\r\nдва\r\n").unwrap();

        let mut b = Buffer::open(&path).unwrap();
        assert!(!b.is_dirty());
        b.replace(0..0, "ноль\n");
        assert!(b.is_dirty());
        b.save().unwrap();
        assert!(!b.is_dirty());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "ноль\r\nодин\r\nдва\r\n"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn non_utf8_is_rejected() {
        let dir = std::env::temp_dir().join(format!("reicod-test-bin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bin.dat");
        std::fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        assert!(matches!(Buffer::open(&path), Err(BufferError::NotUtf8)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn logs_edits_in_bytes_and_points() {
        let mut buffer = Buffer::from_text("fn main() {\n    тест\n}\n");
        let v0 = buffer.version();
        // "тест" -> "ok\nok"
        let start = buffer.line_to_char(1) + 4;
        buffer.replace(start..start + 4, "ok\r\nok");

        let edits: Vec<_> = buffer.edits_since(v0).unwrap().copied().collect();
        assert_eq!(
            edits,
            vec![TextEdit {
                start_byte: 16,
                old_end_byte: 24,
                new_end_byte: 21,
                start_point: (1, 4),
                old_end_point: (1, 12),
                new_end_point: (2, 2),
            }]
        );
        assert_eq!(buffer.edits_since(buffer.version()).unwrap().count(), 0);
    }

    #[test]
    fn reopening_moves_the_version_on() {
        let path = std::env::temp_dir().join(format!("reicod-reopen-{}.txt", std::process::id()));
        fs::write(&path, "one").unwrap();
        let old = Buffer::open(&path).unwrap();
        fs::write(&path, "two").unwrap();
        let mut new = old.reopen().unwrap();
        fs::remove_file(&path).unwrap();

        assert_eq!(new.text(), "two");
        assert!(new.version() > old.version());
        assert!(!new.is_dirty());
        assert!(new.edits_since(old.version()).is_none());
        let before = new.version();
        new.replace(0..0, "x");
        assert_eq!(new.edits_since(before).unwrap().count(), 1);
    }

    #[test]
    fn old_edits_are_dropped() {
        let mut buffer = Buffer::new();
        for _ in 0..MAX_LOGGED_EDITS + 10 {
            buffer.replace(0..0, "x");
        }
        assert!(buffer.edits_since(0).is_none());
        assert_eq!(buffer.edits_since(buffer.version() - 3).unwrap().count(), 3);
    }
}
