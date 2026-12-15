//! Undo/redo history. Stores edits rather than snapshots.

use crate::selection::Selection;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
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

/// One undo step.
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
    /// Whether the next edit may be merged into the last transaction.
    open: bool,
}

impl History {
    /// Records an edit, merging it into the last transaction when `coalesce`
    /// is set and the group is still open (so typing undoes word by word).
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
        // stays open until the caller breaks the group
        self.open = true;
    }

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
