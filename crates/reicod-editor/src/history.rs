//! История правок для undo/redo.
//!
//! Храним не снимки текста, а сами правки (`Edit`): что удалили и что вставили.
//! Отмена = применить правки в обратном порядке, поменяв местами `deleted` и `inserted`.
//! Это экономно по памяти даже для больших файлов.

use crate::selection::Selection;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    /// Позиция начала правки (индекс символа).
    pub start: usize,
    pub deleted: String,
    pub inserted: String,
}

impl Edit {
    pub fn inserted_len(&self) -> usize {
        self.inserted.chars().count()
    }

    pub fn deleted_len(&self) -> usize {
        self.deleted.chars().count()
    }
}

/// Транзакция — то, что отменяется одним Ctrl+Z.
#[derive(Debug, Clone)]
pub struct Transaction {
    pub edits: Vec<Edit>,
    pub selection_before: Selection,
    pub selection_after: Selection,
}

#[derive(Debug, Default)]
pub struct History {
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
    /// Можно ли «дописать» следующую правку в последнюю транзакцию (непрерывный набор текста).
    open: bool,
}

impl History {
    /// Добавить правку. Если `coalesce` и предыдущая транзакция открыта — склеиваем
    /// (набор слова целиком отменяется одним Ctrl+Z, а не по букве).
    pub fn push(&mut self, edit: Edit, before: Selection, after: Selection, coalesce: bool) {
        self.redo.clear();
        if coalesce && self.open {
            if let Some(last) = self.undo.last_mut() {
                last.edits.push(edit);
                last.selection_after = after;
                return;
            }
        }
        self.undo.push(Transaction {
            edits: vec![edit],
            selection_before: before,
            selection_after: after,
        });
        // Новая транзакция открыта для продолжения; закрывает её вызывающий код
        // через `break_group` (движение курсора, Enter, вставка, конец IME-композиции).
        self.open = true;
    }

    /// Закрыть текущую группу: следующая правка начнёт новую транзакцию.
    pub fn break_group(&mut self) {
        self.open = false;
    }

    pub fn pop_undo(&mut self) -> Option<Transaction> {
        self.open = false;
        let tx = self.undo.pop()?;
        self.redo.push(tx.clone());
        Some(tx)
    }

    pub fn pop_redo(&mut self) -> Option<Transaction> {
        self.open = false;
        let tx = self.redo.pop()?;
        self.undo.push(tx.clone());
        Some(tx)
    }
}
