use std::ops::Range;

/// Выделение: `anchor` — где начали выделять, `head` — где сейчас курсор.
/// Пустое выделение (anchor == head) — это просто курсор.
///
/// `head` может быть левее `anchor` (выделяли влево), поэтому для диапазона
/// всегда используйте [`Selection::range`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}

impl Selection {
    pub fn cursor(pos: usize) -> Self {
        Self {
            anchor: pos,
            head: pos,
        }
    }

    pub fn new(anchor: usize, head: usize) -> Self {
        Self { anchor, head }
    }

    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    pub fn reversed(&self) -> bool {
        self.head < self.anchor
    }
}
