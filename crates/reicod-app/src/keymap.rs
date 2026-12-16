//! Default keybindings. `secondary` is Ctrl, or Cmd on macOS.

use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate};
use std::rc::Rc;

use crate::editor_view::{self as editor, KEY_CONTEXT as EDITOR};
use crate::file_tree_panel::{self as tree, KEY_CONTEXT as TREE};
use crate::find_bar::{self as find, KEY_CONTEXT as FIND, REPLACE_CONTEXT as REPLACE};
use crate::pane::{self, KEY_CONTEXT as PANE};
use crate::picker::{self, KEY_CONTEXT as PICKER};
use crate::text_input::KEY_CONTEXT as TEXT_INPUT;
use crate::workspace::{self as ws, KEY_CONTEXT as WORKSPACE};
use crate::Quit;

pub fn bind_keys(cx: &mut App) {
    let bindings: Vec<(&str, Box<dyn Action>, Option<&str>)> = vec![
        ("secondary-q", Box::new(Quit), None),
        ("secondary-o", Box::new(ws::OpenFolder), Some(WORKSPACE)),
        ("secondary-,", Box::new(ws::OpenSettings), Some(WORKSPACE)),
        (
            "secondary-shift-e",
            Box::new(ws::FocusFileTree),
            Some(WORKSPACE),
        ),
        (
            "secondary-k secondary-t",
            Box::new(ws::ToggleTheme),
            Some(WORKSPACE),
        ),
        (
            "secondary-shift-p",
            Box::new(ws::ToggleCommandPalette),
            Some(WORKSPACE),
        ),
        ("f1", Box::new(ws::ToggleCommandPalette), Some(WORKSPACE)),
        (
            "secondary-p",
            Box::new(ws::ToggleFileFinder),
            Some(WORKSPACE),
        ),
        ("ctrl-`", Box::new(ws::ToggleTerminal), Some(WORKSPACE)),
        ("ctrl-shift-`", Box::new(ws::NewTerminal), Some(WORKSPACE)),
        ("up", Box::new(picker::SelectPrev), Some(PICKER)),
        ("down", Box::new(picker::SelectNext), Some(PICKER)),
        ("enter", Box::new(picker::Confirm), Some(PICKER)),
        ("escape", Box::new(picker::Dismiss), Some(PICKER)),
        ("secondary-f", Box::new(editor::Find), Some(EDITOR)),
        (
            "secondary-h",
            Box::new(editor::FindAndReplace),
            Some(EDITOR),
        ),
        ("secondary-f", Box::new(editor::Find), Some(FIND)),
        ("secondary-h", Box::new(editor::FindAndReplace), Some(FIND)),
        ("enter", Box::new(find::SelectNextMatch), Some(FIND)),
        ("shift-enter", Box::new(find::SelectPrevMatch), Some(FIND)),
        ("f3", Box::new(find::SelectNextMatch), Some(FIND)),
        ("shift-f3", Box::new(find::SelectPrevMatch), Some(FIND)),
        ("escape", Box::new(find::CloseFindBar), Some(FIND)),
        ("alt-c", Box::new(find::ToggleCaseSensitive), Some(FIND)),
        ("alt-w", Box::new(find::ToggleWholeWord), Some(FIND)),
        ("alt-r", Box::new(find::ToggleRegex), Some(FIND)),
        ("enter", Box::new(find::ReplaceNext), Some(REPLACE)),
        (
            "secondary-alt-enter",
            Box::new(find::ReplaceAll),
            Some(FIND),
        ),
        ("secondary-w", Box::new(pane::CloseActiveItem), Some(PANE)),
        ("ctrl-tab", Box::new(pane::ActivateNextItem), Some(PANE)),
        (
            "ctrl-shift-tab",
            Box::new(pane::ActivatePrevItem),
            Some(PANE),
        ),
        (
            "ctrl-pagedown",
            Box::new(pane::ActivateNextItem),
            Some(PANE),
        ),
        ("ctrl-pageup", Box::new(pane::ActivatePrevItem), Some(PANE)),
        ("secondary-\\", Box::new(pane::SplitRight), Some(PANE)),
        (
            "secondary-k secondary-\\",
            Box::new(pane::SplitDown),
            Some(PANE),
        ),
        ("up", Box::new(tree::SelectPrev), Some(TREE)),
        ("down", Box::new(tree::SelectNext), Some(TREE)),
        ("left", Box::new(tree::CollapseOrParent), Some(TREE)),
        ("right", Box::new(tree::ExpandOrChild), Some(TREE)),
        ("enter", Box::new(tree::Confirm), Some(TREE)),
        ("space", Box::new(tree::Confirm), Some(TREE)),
        ("escape", Box::new(ws::FocusEditor), Some(TREE)),
        ("f5", Box::new(ws::RefreshFileTree), Some(TREE)),
        ("left", Box::new(editor::MoveLeft), Some(EDITOR)),
        ("right", Box::new(editor::MoveRight), Some(EDITOR)),
        ("up", Box::new(editor::MoveUp), Some(EDITOR)),
        ("down", Box::new(editor::MoveDown), Some(EDITOR)),
        ("shift-left", Box::new(editor::SelectLeft), Some(EDITOR)),
        ("shift-right", Box::new(editor::SelectRight), Some(EDITOR)),
        ("shift-up", Box::new(editor::SelectUp), Some(EDITOR)),
        ("shift-down", Box::new(editor::SelectDown), Some(EDITOR)),
        ("home", Box::new(editor::MoveLineStart), Some(EDITOR)),
        ("end", Box::new(editor::MoveLineEnd), Some(EDITOR)),
        (
            "shift-home",
            Box::new(editor::SelectLineStart),
            Some(EDITOR),
        ),
        ("shift-end", Box::new(editor::SelectLineEnd), Some(EDITOR)),
        ("pageup", Box::new(editor::PageUp), Some(EDITOR)),
        ("pagedown", Box::new(editor::PageDown), Some(EDITOR)),
        ("backspace", Box::new(editor::Backspace), Some(EDITOR)),
        ("shift-backspace", Box::new(editor::Backspace), Some(EDITOR)),
        ("delete", Box::new(editor::Delete), Some(EDITOR)),
        ("enter", Box::new(editor::Newline), Some(EDITOR)),
        ("shift-enter", Box::new(editor::Newline), Some(EDITOR)),
        ("tab", Box::new(editor::Tab), Some(EDITOR)),
        ("secondary-a", Box::new(editor::SelectAll), Some(EDITOR)),
        ("secondary-c", Box::new(editor::Copy), Some(EDITOR)),
        ("secondary-x", Box::new(editor::Cut), Some(EDITOR)),
        ("secondary-v", Box::new(editor::Paste), Some(EDITOR)),
        ("secondary-z", Box::new(editor::Undo), Some(EDITOR)),
        ("secondary-shift-z", Box::new(editor::Redo), Some(EDITOR)),
        ("secondary-s", Box::new(editor::Save), Some(EDITOR)),
    ];
    let mut bindings = bindings;

    if cfg!(target_os = "macos") {
        bindings.extend([
            (
                "alt-left",
                Box::new(editor::MoveWordLeft) as Box<dyn Action>,
                Some(EDITOR),
            ),
            ("alt-right", Box::new(editor::MoveWordRight), Some(EDITOR)),
            (
                "alt-shift-left",
                Box::new(editor::SelectWordLeft),
                Some(EDITOR),
            ),
            (
                "alt-shift-right",
                Box::new(editor::SelectWordRight),
                Some(EDITOR),
            ),
            (
                "alt-backspace",
                Box::new(editor::DeleteWordLeft),
                Some(EDITOR),
            ),
            (
                "alt-delete",
                Box::new(editor::DeleteWordRight),
                Some(EDITOR),
            ),
            ("cmd-left", Box::new(editor::MoveLineStart), Some(EDITOR)),
            ("cmd-right", Box::new(editor::MoveLineEnd), Some(EDITOR)),
            ("cmd-up", Box::new(editor::MoveDocStart), Some(EDITOR)),
            ("cmd-down", Box::new(editor::MoveDocEnd), Some(EDITOR)),
            (
                "cmd-shift-up",
                Box::new(editor::SelectDocStart),
                Some(EDITOR),
            ),
            (
                "cmd-shift-down",
                Box::new(editor::SelectDocEnd),
                Some(EDITOR),
            ),
        ]);
    } else {
        bindings.extend([
            (
                "ctrl-left",
                Box::new(editor::MoveWordLeft) as Box<dyn Action>,
                Some(EDITOR),
            ),
            ("ctrl-right", Box::new(editor::MoveWordRight), Some(EDITOR)),
            (
                "ctrl-shift-left",
                Box::new(editor::SelectWordLeft),
                Some(EDITOR),
            ),
            (
                "ctrl-shift-right",
                Box::new(editor::SelectWordRight),
                Some(EDITOR),
            ),
            (
                "ctrl-backspace",
                Box::new(editor::DeleteWordLeft),
                Some(EDITOR),
            ),
            (
                "ctrl-delete",
                Box::new(editor::DeleteWordRight),
                Some(EDITOR),
            ),
            ("ctrl-home", Box::new(editor::MoveDocStart), Some(EDITOR)),
            ("ctrl-end", Box::new(editor::MoveDocEnd), Some(EDITOR)),
            (
                "ctrl-shift-home",
                Box::new(editor::SelectDocStart),
                Some(EDITOR),
            ),
            (
                "ctrl-shift-end",
                Box::new(editor::SelectDocEnd),
                Some(EDITOR),
            ),
            ("ctrl-y", Box::new(editor::Redo), Some(EDITOR)),
        ]);
    }

    // text fields reuse the editor's cursor and editing keys, except the
    // multi-line ones, which go to whatever holds the field (e.g. a picker)
    const NOT_IN_TEXT_INPUT: &[&str] = &[
        "up",
        "down",
        "shift-up",
        "shift-down",
        "pageup",
        "pagedown",
        "enter",
        "shift-enter",
        "tab",
        "secondary-s",
    ];
    let text_input: Vec<_> = bindings
        .iter()
        .filter(|(keys, _, context)| *context == Some(EDITOR) && !NOT_IN_TEXT_INPUT.contains(keys))
        .map(|(keys, action, _)| (*keys, action.boxed_clone(), Some(TEXT_INPUT)))
        .collect();
    bindings.extend(text_input);

    let loaded: Vec<KeyBinding> = bindings
        .into_iter()
        .filter_map(|(keys, action, context)| {
            let predicate = context
                .map(|c| Rc::new(KeyBindingContextPredicate::parse(c).expect("bad key context")));
            KeyBinding::load(keys, action, predicate, false, None, cx)
                .map_err(|err| log::error!("bad binding {keys:?}: {err}"))
                .ok()
        })
        .collect();
    cx.bind_keys(loaded);
}
