//! `EditorState` — логика редактирования без UI: курсор, выделение, правки, undo/redo,
//! IME-композиция. UI только переводит события клавиатуры/мыши в вызовы этих методов
//! и рисует результат. Благодаря этому всё поведение покрывается обычными unit-тестами.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

use crate::buffer::Buffer;
use crate::history::{Edit, History};
use crate::selection::Selection;

pub const TAB_SIZE: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LastAction {
    None,
    /// Набор текста; хранит позицию, где закончилась последняя вставка.
    Typing {
        end: usize,
    },
    Deleting,
}

pub struct EditorState {
    buffer: Buffer,
    selection: Selection,
    /// «Желаемая» колонка при движении вверх/вниз: если пройти через короткую строку,
    /// курсор вернётся на прежнюю колонку на длинной.
    goal_column: Option<usize>,
    /// Диапазон «составляемого» текста IME (например, набор японского/китайского
    /// или мёртвые клавиши). Пока он есть, текст подчёркивается и ещё не «зафиксирован».
    marked: Option<Range<usize>>,
    history: History,
    last_action: LastAction,
}

impl EditorState {
    pub fn new(buffer: Buffer) -> Self {
        Self {
            buffer,
            selection: Selection::default(),
            goal_column: None,
            marked: None,
            history: History::default(),
            last_action: LastAction::None,
        }
    }

    pub fn from_text(text: &str) -> Self {
        Self::new(Buffer::from_text(text))
    }

    pub fn buffer(&self) -> &Buffer {
        &self.buffer
    }

    pub fn buffer_mut(&mut self) -> &mut Buffer {
        &mut self.buffer
    }

    pub fn text(&self) -> String {
        self.buffer.text()
    }

    pub fn selection(&self) -> Selection {
        self.selection
    }

    pub fn cursor(&self) -> usize {
        self.selection.head
    }

    pub fn marked_range(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    /// (строка, колонка) курсора, обе с нуля; колонка — в символах.
    pub fn cursor_point(&self) -> (usize, usize) {
        let pos = self.cursor();
        let line = self.buffer.char_to_line(pos);
        (line, pos - self.buffer.line_to_char(line))
    }

    pub fn selected_text(&self) -> String {
        self.buffer.slice_to_string(self.selection.range())
    }

    // ------------------------------------------------------------------
    // Движение курсора
    // ------------------------------------------------------------------

    /// Поставить курсор в `pos`. С `select = true` расширяет выделение (Shift).
    pub fn set_cursor(&mut self, pos: usize, select: bool) {
        let pos = pos.min(self.buffer.len_chars());
        self.selection = if select {
            Selection::new(self.selection.anchor, pos)
        } else {
            Selection::cursor(pos)
        };
        self.goal_column = None;
        self.end_group();
    }

    pub fn select_all(&mut self) {
        self.selection = Selection::new(0, self.buffer.len_chars());
        self.goal_column = None;
        self.end_group();
    }

    pub fn move_left(&mut self, select: bool) {
        let sel = self.selection;
        let target = if !select && !sel.is_empty() {
            sel.range().start
        } else {
            self.prev_grapheme(sel.head)
        };
        self.set_cursor(target, select);
    }

    pub fn move_right(&mut self, select: bool) {
        let sel = self.selection;
        let target = if !select && !sel.is_empty() {
            sel.range().end
        } else {
            self.next_grapheme(sel.head)
        };
        self.set_cursor(target, select);
    }

    pub fn move_word_left(&mut self, select: bool) {
        let target = self.prev_word_start(self.cursor());
        self.set_cursor(target, select);
    }

    pub fn move_word_right(&mut self, select: bool) {
        let target = self.next_word_end(self.cursor());
        self.set_cursor(target, select);
    }

    /// Вертикальное движение на `delta` строк (отрицательное — вверх).
    pub fn move_vertical(&mut self, delta: isize, select: bool) {
        let (line, col) = self.cursor_point();
        let goal = self.goal_column.unwrap_or(col);
        let last_line = self.buffer.len_lines() - 1;
        let target = if delta < 0 && line == 0 {
            0
        } else if delta > 0 && line == last_line {
            self.buffer.len_chars()
        } else {
            let new_line = (line as isize + delta).clamp(0, last_line as isize) as usize;
            self.buffer.line_to_char(new_line) + goal.min(self.buffer.line_len(new_line))
        };
        self.set_cursor(target, select);
        self.goal_column = Some(goal);
    }

    pub fn move_up(&mut self, select: bool) {
        self.move_vertical(-1, select);
    }

    pub fn move_down(&mut self, select: bool) {
        self.move_vertical(1, select);
    }

    /// «Умный» Home: сначала к первому непробельному символу, повторно — к началу строки.
    pub fn move_line_start(&mut self, select: bool) {
        let (line, col) = self.cursor_point();
        let line_start = self.buffer.line_to_char(line);
        let indent = self
            .buffer
            .line_text(line)
            .chars()
            .take_while(|c| c.is_whitespace())
            .count();
        let target = if col == indent {
            line_start
        } else {
            line_start + indent
        };
        self.set_cursor(target, select);
    }

    pub fn move_line_end(&mut self, select: bool) {
        let (line, _) = self.cursor_point();
        let target = self.buffer.line_to_char(line) + self.buffer.line_len(line);
        self.set_cursor(target, select);
    }

    pub fn move_doc_start(&mut self, select: bool) {
        self.set_cursor(0, select);
    }

    pub fn move_doc_end(&mut self, select: bool) {
        self.set_cursor(self.buffer.len_chars(), select);
    }

    /// Выделить слово под позицией (двойной клик).
    pub fn select_word_at(&mut self, pos: usize) {
        let pos = pos.min(self.buffer.len_chars());
        let kind = |i: usize| self.buffer.char_at(i).map(CharKind::of);
        let Some(k) = kind(pos).or_else(|| pos.checked_sub(1).and_then(kind)) else {
            return;
        };
        let mut start = pos;
        while start > 0 && kind(start - 1) == Some(k) {
            start -= 1;
        }
        let mut end = pos;
        while kind(end) == Some(k) {
            end += 1;
        }
        self.selection = Selection::new(start, end);
        self.goal_column = None;
        self.end_group();
    }

    /// Выделить строку целиком вместе с переводом строки (тройной клик).
    pub fn select_line_at(&mut self, pos: usize) {
        let line = self.buffer.char_to_line(pos.min(self.buffer.len_chars()));
        let start = self.buffer.line_to_char(line);
        let end = if line + 1 < self.buffer.len_lines() {
            self.buffer.line_to_char(line + 1)
        } else {
            self.buffer.len_chars()
        };
        self.selection = Selection::new(start, end);
        self.goal_column = None;
        self.end_group();
    }

    // ------------------------------------------------------------------
    // Правки
    // ------------------------------------------------------------------

    /// Вставить текст вместо выделения (обычный набор и вставка из буфера обмена).
    pub fn insert(&mut self, text: &str) {
        let range = self.selection.range();
        let text = normalize(text);
        let len = text.chars().count();
        // Одиночный символ (обычный набор) склеиваем с предыдущим набором;
        // пробел начинает новую группу — так Ctrl+Z отменяет по словам.
        let typed_char = len == 1 && text != "\n";
        let coalesce = typed_char
            && range.is_empty()
            && matches!(self.last_action, LastAction::Typing { end } if end == range.start)
            && !text.starts_with(char::is_whitespace);
        let end = range.start + len;
        self.edit(range, &text, Selection::cursor(end), coalesce);
        if typed_char {
            self.last_action = LastAction::Typing { end };
        } else {
            // Enter, вставка из буфера, Tab — отдельные шаги undo.
            self.end_group();
        }
    }

    /// Enter: перевод строки + отступ текущей строки.
    pub fn newline(&mut self) {
        let (line, col) = self.cursor_point();
        let indent: String = self
            .buffer
            .line_text(line)
            .chars()
            .take(col)
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        self.insert(&format!("\n{indent}"));
    }

    /// Tab: пробелы до следующей позиции табуляции.
    pub fn insert_tab(&mut self) {
        let (_, col) = self.cursor_point();
        let n = TAB_SIZE - col % TAB_SIZE;
        self.insert(&" ".repeat(n));
    }

    pub fn backspace(&mut self) {
        let range = if self.selection.is_empty() {
            self.prev_grapheme(self.cursor())..self.cursor()
        } else {
            self.selection.range()
        };
        self.delete_range(range);
    }

    pub fn delete_forward(&mut self) {
        let range = if self.selection.is_empty() {
            self.cursor()..self.next_grapheme(self.cursor())
        } else {
            self.selection.range()
        };
        self.delete_range(range);
    }

    pub fn delete_word_left(&mut self) {
        let range = if self.selection.is_empty() {
            self.prev_word_start(self.cursor())..self.cursor()
        } else {
            self.selection.range()
        };
        self.delete_range(range);
    }

    pub fn delete_word_right(&mut self) {
        let range = if self.selection.is_empty() {
            self.cursor()..self.next_word_end(self.cursor())
        } else {
            self.selection.range()
        };
        self.delete_range(range);
    }

    /// Вырезать: возвращает текст для буфера обмена. Без выделения — вся строка.
    pub fn cut(&mut self) -> String {
        if self.selection.is_empty() {
            let (line, _) = self.cursor_point();
            let start = self.buffer.line_to_char(line);
            let end = if line + 1 < self.buffer.len_lines() {
                self.buffer.line_to_char(line + 1)
            } else {
                self.buffer.len_chars()
            };
            let text = self.buffer.slice_to_string(start..end);
            self.delete_range(start..end);
            text
        } else {
            let text = self.selected_text();
            self.delete_range(self.selection.range());
            text
        }
    }

    pub fn undo(&mut self) -> bool {
        self.marked = None;
        let Some(tx) = self.history.pop_undo() else {
            return false;
        };
        for e in tx.edits.iter().rev() {
            self.buffer
                .replace(e.start..e.start + e.inserted_len(), &e.deleted);
        }
        self.selection = tx.selection_before;
        self.goal_column = None;
        self.last_action = LastAction::None;
        true
    }

    pub fn redo(&mut self) -> bool {
        self.marked = None;
        let Some(tx) = self.history.pop_redo() else {
            return false;
        };
        for e in &tx.edits {
            self.buffer
                .replace(e.start..e.start + e.deleted_len(), &e.inserted);
        }
        self.selection = tx.selection_after;
        self.goal_column = None;
        self.last_action = LastAction::None;
        true
    }

    // ------------------------------------------------------------------
    // IME / платформенный ввод.
    // GPUI вызывает эти методы через `EntityInputHandler` (диапазоны там в UTF-16,
    // UI-слой конвертирует их в символы перед вызовом).
    // ------------------------------------------------------------------

    /// Зафиксировать текст: заменить `range` (по умолчанию — составляемый текст
    /// или выделение) и снять «составление».
    pub fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str) {
        let was_composing = self.marked.is_some();
        let range = self.clamp(
            range
                .or_else(|| self.marked.clone())
                .unwrap_or(self.selection.range()),
        );
        self.marked = None;
        if was_composing || range != self.selection.range() {
            let text = normalize(text);
            let end = range.start + text.chars().count();
            self.edit(range, &text, Selection::cursor(end), was_composing);
            self.last_action = LastAction::Typing { end };
            self.history.break_group();
        } else {
            self.insert(text);
        }
    }

    /// Промежуточный текст IME: заменяет `range` и помечает вставленное как «составляемое».
    /// `selected` — выделение внутри нового текста (в символах относительно его начала).
    pub fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
    ) {
        let range = self.clamp(
            range
                .or_else(|| self.marked.clone())
                .unwrap_or(self.selection.range()),
        );
        // Все шаги одной композиции склеиваются в одну транзакцию undo.
        let coalesce = self.marked.is_some();
        if !coalesce {
            self.history.break_group();
        }
        let text = normalize(text);
        let len = text.chars().count();
        let start = range.start;
        let new_sel = match selected {
            Some(s) => Selection::new(start + s.start.min(len), start + s.end.min(len)),
            None => Selection::cursor(start + len),
        };
        self.edit(range, &text, new_sel, coalesce);
        self.marked = (len > 0).then(|| start..start + len);
        self.last_action = LastAction::None;
    }

    pub fn unmark_text(&mut self) {
        self.marked = None;
        self.history.break_group();
    }

    // ------------------------------------------------------------------
    // Внутреннее
    // ------------------------------------------------------------------

    fn delete_range(&mut self, range: Range<usize>) {
        if range.is_empty() {
            return;
        }
        let coalesce = self.last_action == LastAction::Deleting && self.selection.is_empty();
        let start = range.start;
        if !coalesce {
            self.history.break_group();
        }
        self.edit(range, "", Selection::cursor(start), coalesce);
        self.last_action = LastAction::Deleting;
    }

    /// Единственная точка, через которую меняется буфер (кроме undo/redo).
    fn edit(&mut self, range: Range<usize>, text: &str, after: Selection, coalesce: bool) {
        let before = self.selection;
        let deleted = self.buffer.replace(range.clone(), text);
        self.history.push(
            Edit {
                start: range.start,
                deleted,
                inserted: text.to_string(),
            },
            before,
            after,
            coalesce,
        );
        self.selection = after;
        self.goal_column = None;
    }

    fn end_group(&mut self) {
        self.last_action = LastAction::None;
        self.history.break_group();
    }

    fn clamp(&self, range: Range<usize>) -> Range<usize> {
        let len = self.buffer.len_chars();
        range.start.min(len)..range.end.min(len)
    }

    /// Предыдущая граница графемы. Графема — то, что пользователь видит как «один символ»:
    /// `é` из двух code point'ов, эмодзи с модификаторами и т.п. Курсор никогда не встаёт внутрь.
    pub fn prev_grapheme(&self, pos: usize) -> usize {
        if pos == 0 {
            return 0;
        }
        let line = self.buffer.char_to_line(pos);
        let line_start = self.buffer.line_to_char(line);
        let col = pos - line_start;
        if col == 0 {
            return pos - 1; // перескакиваем через `\n` на предыдущую строку
        }
        let boundaries = grapheme_boundaries(&self.buffer.line_text(line));
        let prev = boundaries
            .iter()
            .rev()
            .find(|&&b| b < col)
            .copied()
            .unwrap_or(0);
        line_start + prev
    }

    pub fn next_grapheme(&self, pos: usize) -> usize {
        let len = self.buffer.len_chars();
        if pos >= len {
            return len;
        }
        let line = self.buffer.char_to_line(pos);
        let line_start = self.buffer.line_to_char(line);
        let col = pos - line_start;
        let line_len = self.buffer.line_len(line);
        if col >= line_len {
            return pos + 1;
        }
        let boundaries = grapheme_boundaries(&self.buffer.line_text(line));
        let next = boundaries
            .iter()
            .find(|&&b| b > col)
            .copied()
            .unwrap_or(line_len);
        line_start + next
    }

    fn prev_word_start(&self, pos: usize) -> usize {
        let rope = self.buffer.rope();
        let mut i = pos;
        // Пропускаем пробелы (не переходя строку, если перед курсором есть текст).
        while i > 0 && matches!(rope.char(i - 1), ' ' | '\t') {
            i -= 1;
        }
        if i == 0 {
            return 0;
        }
        let kind = CharKind::of(rope.char(i - 1));
        if kind == CharKind::Newline {
            return i - 1;
        }
        while i > 0 && CharKind::of(rope.char(i - 1)) == kind {
            i -= 1;
        }
        i
    }

    fn next_word_end(&self, pos: usize) -> usize {
        let rope = self.buffer.rope();
        let len = rope.len_chars();
        let mut i = pos;
        while i < len && matches!(rope.char(i), ' ' | '\t') {
            i += 1;
        }
        if i >= len {
            return len;
        }
        let kind = CharKind::of(rope.char(i));
        if kind == CharKind::Newline {
            return i + 1;
        }
        while i < len && CharKind::of(rope.char(i)) == kind {
            i += 1;
        }
        i
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CharKind {
    Word,
    Whitespace,
    Newline,
    Punctuation,
}

impl CharKind {
    fn of(c: char) -> Self {
        if c == '\n' {
            CharKind::Newline
        } else if c.is_whitespace() {
            CharKind::Whitespace
        } else if c.is_alphanumeric() || c == '_' {
            CharKind::Word
        } else {
            CharKind::Punctuation
        }
    }
}

/// Границы графем в строке, в индексах символов (а не байтов!).
fn grapheme_boundaries(line: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut chars = 0;
    for g in line.graphemes(true) {
        out.push(chars);
        chars += g.chars().count();
    }
    out.push(chars);
    out
}

fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(text: &str, cursor: usize) -> EditorState {
        let mut s = EditorState::from_text(text);
        s.set_cursor(cursor, false);
        s
    }

    #[test]
    fn typing_cyrillic() {
        let mut s = state("", 0);
        for c in "Привет, мир".chars() {
            s.insert(&c.to_string());
        }
        assert_eq!(s.text(), "Привет, мир");
        assert_eq!(s.cursor(), 11);
    }

    #[test]
    fn grapheme_navigation_skips_combining_and_emoji() {
        // "е" + U+0301 (комбинируемое ударение) и эмодзи-семья из 7 code point'ов.
        let text = "е\u{301}👨‍👩‍👧x";
        let mut s = state(text, 0);
        s.move_right(false);
        assert_eq!(s.cursor(), 2);
        s.move_right(false);
        assert_eq!(s.cursor(), 7);
        s.backspace();
        assert_eq!(s.text(), "е\u{301}x");
        s.backspace();
        assert_eq!(s.text(), "x");
    }

    #[test]
    fn left_right_cross_lines() {
        let mut s = state("ab\ncd", 2);
        s.move_right(false);
        assert_eq!(s.cursor_point(), (1, 0));
        s.move_left(false);
        assert_eq!(s.cursor_point(), (0, 2));
    }

    #[test]
    fn vertical_movement_keeps_goal_column() {
        let mut s = state("длинная строка\nкор\nещё одна длинная", 10);
        s.move_down(false);
        assert_eq!(s.cursor_point(), (1, 3));
        s.move_down(false);
        assert_eq!(s.cursor_point(), (2, 10));
        s.move_up(false);
        s.move_up(false);
        assert_eq!(s.cursor_point(), (0, 10));
        s.move_up(false);
        assert_eq!(s.cursor(), 0);
    }

    #[test]
    fn selection_with_shift_and_replace() {
        let mut s = state("hello world", 0);
        for _ in 0..5 {
            s.move_right(true);
        }
        assert_eq!(s.selected_text(), "hello");
        s.insert("привет");
        assert_eq!(s.text(), "привет world");
    }

    #[test]
    fn word_movement() {
        let mut s = state("fn parse_config(path: &str)", 0);
        s.move_word_right(false);
        assert_eq!(s.cursor(), 2);
        s.move_word_right(false);
        assert_eq!(s.cursor(), 15);
        s.move_word_left(false);
        assert_eq!(s.cursor(), 3);
        s.select_word_at(5);
        assert_eq!(s.selected_text(), "parse_config");
    }

    #[test]
    fn smart_home() {
        let mut s = state("    let x = 1;", 10);
        s.move_line_start(false);
        assert_eq!(s.cursor(), 4);
        s.move_line_start(false);
        assert_eq!(s.cursor(), 0);
        s.move_line_end(false);
        assert_eq!(s.cursor(), 14);
    }

    #[test]
    fn newline_keeps_indent() {
        let mut s = state("    let x = 1;", 14);
        s.newline();
        s.insert("y");
        assert_eq!(s.text(), "    let x = 1;\n    y");
    }

    #[test]
    fn tab_aligns_to_tab_stop() {
        let mut s = state("ab", 2);
        s.insert_tab();
        assert_eq!(s.text(), "ab  ");
    }

    #[test]
    fn undo_groups_typing_into_words() {
        let mut s = state("", 0);
        for c in "abc def".chars() {
            s.insert(&c.to_string());
        }
        assert!(s.undo());
        assert_eq!(s.text(), "abc");
        assert!(s.undo());
        assert_eq!(s.text(), "");
        assert!(!s.undo());
        assert!(s.redo());
        assert!(s.redo());
        assert_eq!(s.text(), "abc def");
        assert_eq!(s.cursor(), 7);
    }

    #[test]
    fn cursor_move_breaks_undo_group() {
        let mut s = state("", 0);
        s.insert("a");
        s.insert("b");
        s.move_left(false);
        s.insert("c");
        assert_eq!(s.text(), "acb");
        s.undo();
        assert_eq!(s.text(), "ab");
    }

    #[test]
    fn undo_restores_selection() {
        let mut s = state("hello", 0);
        s.select_all();
        s.backspace();
        assert_eq!(s.text(), "");
        s.undo();
        assert_eq!(s.text(), "hello");
        assert_eq!(s.selection().range(), 0..5);
    }

    #[test]
    fn ime_composition_then_commit() {
        // Эмуляция японского IME: набираем «に», потом «にほ», потом фиксируем «日本».
        let mut s = state("a", 1);
        s.replace_and_mark_text_in_range(None, "に", None);
        assert_eq!(s.marked_range(), Some(1..2));
        s.replace_and_mark_text_in_range(None, "にほ", None);
        assert_eq!(s.text(), "aにほ");
        assert_eq!(s.marked_range(), Some(1..3));
        s.replace_text_in_range(None, "日本");
        assert_eq!(s.text(), "a日本");
        assert_eq!(s.marked_range(), None);
        assert_eq!(s.cursor(), 3);
        // Вся композиция отменяется одним шагом.
        s.undo();
        assert_eq!(s.text(), "a");
    }

    #[test]
    fn ime_composition_cancel_with_empty_text() {
        let mut s = state("x", 1);
        s.replace_and_mark_text_in_range(None, "´", None);
        s.replace_and_mark_text_in_range(None, "", None);
        assert_eq!(s.text(), "x");
        assert_eq!(s.marked_range(), None);
    }

    #[test]
    fn dead_key_accent_commit() {
        let mut s = state("", 0);
        s.replace_and_mark_text_in_range(None, "´", None);
        s.replace_text_in_range(None, "é");
        assert_eq!(s.text(), "é");
    }

    #[test]
    fn cut_whole_line_without_selection() {
        let mut s = state("one\ntwo\nthree", 5);
        assert_eq!(s.cut(), "two\n");
        assert_eq!(s.text(), "one\nthree");
    }

    #[test]
    fn paste_with_crlf_is_normalized() {
        let mut s = state("", 0);
        s.insert("a\r\nb");
        assert_eq!(s.text(), "a\nb");
        assert_eq!(s.cursor(), 3);
        s.undo();
        assert_eq!(s.text(), "");
    }
}
