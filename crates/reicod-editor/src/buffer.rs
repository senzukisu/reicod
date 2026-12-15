//! Текстовый буфер: rope + метаданные файла (путь, переводы строк, BOM).
//!
//! Внутри буфера все переводы строк всегда `\n`. Исходный стиль (`\r\n` или `\n`)
//! запоминаем при загрузке и восстанавливаем при сохранении — так остальному коду
//! не нужно думать о Windows-переводах строк.
//!
//! Все позиции в ядре — **индексы символов** (`char`, Unicode scalar value), это
//! «родная» единица ropey. В UTF-16 (её требует IME в GPUI) конвертируем только
//! на границе с UI через [`Buffer::char_to_utf16`] / [`Buffer::utf16_to_char`].

use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};

use ropey::Rope;

const UTF8_BOM: &str = "\u{feff}";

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

    /// Стиль по большинству: если в файле есть хоть один `\r\n`, считаем его CRLF.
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
    /// Счётчик изменений; сравниваем с `saved_version`, чтобы понять, «грязный» ли буфер.
    version: u64,
    saved_version: u64,
}

impl Buffer {
    pub fn new() -> Self {
        Self::from_text("")
    }

    /// Буфер из строки. CRLF нормализуется в LF, BOM срезается.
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

    /// Сохраняет буфер атомарно: пишем во временный файл рядом и переименовываем.
    /// Если процесс упадёт посреди записи, исходный файл останется целым.
    pub fn save(&mut self) -> Result<(), BufferError> {
        let path = self.path.clone().ok_or(BufferError::NoPath)?;
        let text = self.to_file_text();

        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let tmp = path.with_file_name(format!(".{file_name}.reicod-tmp"));
        fs::write(&tmp, text.as_bytes())?;
        // На Windows std::fs::rename заменяет существующий файл (MoveFileExW с REPLACE_EXISTING).
        if let Err(err) = fs::rename(&tmp, &path) {
            let _ = fs::remove_file(&tmp);
            return Err(err.into());
        }
        self.saved_version = self.version;
        Ok(())
    }

    /// Текст в том виде, в каком он будет записан на диск.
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

    pub fn set_path(&mut self, path: PathBuf) {
        self.path = Some(path);
    }

    pub fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    /// Монотонный счётчик правок: удобно, чтобы понять, менялся ли текст.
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

    /// Длина строки в символах **без** завершающего `\n`.
    pub fn line_len(&self, line: usize) -> usize {
        let slice = self.rope.line(line);
        let len = slice.len_chars();
        if len > 0 && slice.char(len - 1) == '\n' {
            len - 1
        } else {
            len
        }
    }

    /// Содержимое строки без `\n`.
    pub fn line_text(&self, line: usize) -> String {
        let start = self.line_to_char(line);
        self.slice_to_string(start..start + self.line_len(line))
    }

    /// Заменяет диапазон символов текстом. Возвращает удалённый текст (нужен для undo).
    pub fn replace(&mut self, range: Range<usize>, text: &str) -> String {
        let removed = self.slice_to_string(range.clone());
        if !range.is_empty() {
            self.rope.remove(range.clone());
        }
        if !text.is_empty() {
            // Вставленный текст тоже нормализуем: вставка из буфера обмена Windows приходит с \r\n.
            if text.contains('\r') {
                self.rope.insert(range.start, &text.replace("\r\n", "\n"));
            } else {
                self.rope.insert(range.start, text);
            }
        }
        self.version += 1;
        removed
    }

    // --- UTF-16 (для IME и платформенного ввода) ---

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
        // 😀 — один char, но две UTF-16 единицы.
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
}
