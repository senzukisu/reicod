//! Default keybindings. `secondary` is Ctrl, or Cmd on macOS.

use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate};
use std::rc::Rc;

use crate::editor_view::{self as editor, KEY_CONTEXT as EDITOR};
use crate::file_tree_panel::{self as tree, KEY_CONTEXT as TREE};
use crate::find_bar::{self as find, KEY_CONTEXT as FIND, REPLACE_CONTEXT as REPLACE};
use crate::pane::{self, KEY_CONTEXT as PANE};
use crate::picker::{self, KEY_CONTEXT as PICKER};
use crate::settings_window::{self as settings, KEY_CONTEXT as SETTINGS};
use crate::text_input::KEY_CONTEXT as TEXT_INPUT;
use crate::workspace::{self as ws, KEY_CONTEXT as WORKSPACE};
use crate::Quit;

/// Which editor the shortcuts imitate. Everything else stays the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Preset {
    #[default]
    VsCode,
    JetBrains,
    Sublime,
}

impl Preset {
    pub const ALL: [Preset; 3] = [Preset::VsCode, Preset::JetBrains, Preset::Sublime];

    pub fn from_setting(value: Option<&str>) -> Self {
        match value.map(str::to_lowercase).as_deref() {
            Some("jetbrains" | "idea" | "intellij") => Preset::JetBrains,
            Some("sublime" | "sublime_text") => Preset::Sublime,
            _ => Preset::VsCode,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Preset::VsCode => "vscode",
            Preset::JetBrains => "jetbrains",
            Preset::Sublime => "sublime",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Preset::VsCode => "VS Code",
            Preset::JetBrains => "JetBrains (IntelliJ, PyCharm, RustRover…)",
            Preset::Sublime => "Sublime Text",
        }
    }

    /// Bindings added on top of the common ones; later bindings win.
    fn bindings(self) -> Vec<(&'static str, Box<dyn Action>, Option<&'static str>)> {
        match self {
            Preset::VsCode => vec![
                ("ctrl-shift-k", Box::new(editor::DeleteLine), Some(EDITOR)),
                (
                    "shift-alt-down",
                    Box::new(editor::DuplicateLine),
                    Some(EDITOR),
                ),
                ("alt-up", Box::new(editor::MoveLineUp), Some(EDITOR)),
                ("alt-down", Box::new(editor::MoveLineDown), Some(EDITOR)),
                ("ctrl-b", Box::new(ws::FocusFileTree), Some(WORKSPACE)),
            ],
            Preset::JetBrains => vec![
                (
                    "ctrl-shift-a",
                    Box::new(ws::ToggleCommandPalette),
                    Some(WORKSPACE),
                ),
                (
                    "ctrl-shift-n",
                    Box::new(ws::ToggleFileFinder),
                    Some(WORKSPACE),
                ),
                ("ctrl-alt-s", Box::new(ws::OpenSettings), Some(WORKSPACE)),
                ("alt-f12", Box::new(ws::ToggleTerminal), Some(WORKSPACE)),
                ("alt-1", Box::new(ws::FocusFileTree), Some(WORKSPACE)),
                ("ctrl-f4", Box::new(pane::CloseActiveItem), Some(PANE)),
                ("alt-right", Box::new(pane::ActivateNextItem), Some(PANE)),
                ("alt-left", Box::new(pane::ActivatePrevItem), Some(PANE)),
                ("ctrl-r", Box::new(editor::FindAndReplace), Some(EDITOR)),
                ("ctrl-r", Box::new(editor::FindAndReplace), Some(FIND)),
                ("ctrl-y", Box::new(editor::DeleteLine), Some(EDITOR)),
                ("ctrl-d", Box::new(editor::DuplicateLine), Some(EDITOR)),
                ("ctrl-shift-up", Box::new(editor::MoveLineUp), Some(EDITOR)),
                (
                    "ctrl-shift-down",
                    Box::new(editor::MoveLineDown),
                    Some(EDITOR),
                ),
                ("alt-shift-up", Box::new(editor::MoveLineUp), Some(EDITOR)),
                (
                    "alt-shift-down",
                    Box::new(editor::MoveLineDown),
                    Some(EDITOR),
                ),
            ],
            Preset::Sublime => vec![
                ("ctrl-shift-k", Box::new(editor::DeleteLine), Some(EDITOR)),
                (
                    "ctrl-shift-d",
                    Box::new(editor::DuplicateLine),
                    Some(EDITOR),
                ),
                ("ctrl-shift-up", Box::new(editor::MoveLineUp), Some(EDITOR)),
                (
                    "ctrl-shift-down",
                    Box::new(editor::MoveLineDown),
                    Some(EDITOR),
                ),
                (
                    "ctrl-k ctrl-b",
                    Box::new(ws::FocusFileTree),
                    Some(WORKSPACE),
                ),
                (
                    "ctrl-pagedown",
                    Box::new(pane::ActivateNextItem),
                    Some(PANE),
                ),
                ("ctrl-pageup", Box::new(pane::ActivatePrevItem), Some(PANE)),
            ],
        }
    }
}

struct ActivePreset(Preset);
impl gpui::Global for ActivePreset {}

/// Binds all keys for `preset`; does nothing if it's already active.
pub fn set_preset(preset: Preset, cx: &mut App) {
    if cx
        .try_global::<ActivePreset>()
        .is_some_and(|p| p.0 == preset)
    {
        return;
    }
    cx.set_global(ActivePreset(preset));
    cx.clear_key_bindings();
    bind_keys(preset, cx);
}

fn bind_keys(preset: Preset, cx: &mut App) {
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
            // menus show the last binding, so F1 comes first
            "f1",
            Box::new(ws::ToggleCommandPalette),
            Some(WORKSPACE),
        ),
        (
            "secondary-shift-p",
            Box::new(ws::ToggleCommandPalette),
            Some(WORKSPACE),
        ),
        (
            "secondary-p",
            Box::new(ws::ToggleFileFinder),
            Some(WORKSPACE),
        ),
        (
            "secondary-shift-f",
            Box::new(ws::SearchProject),
            Some(WORKSPACE),
        ),
        ("ctrl-`", Box::new(ws::ToggleTerminal), Some(WORKSPACE)),
        (
            "secondary-shift-g",
            Box::new(ws::ToggleGitPanel),
            Some(WORKSPACE),
        ),
        (
            "enter",
            Box::new(crate::git_panel::CommitStaged),
            Some(crate::git_panel::KEY_CONTEXT),
        ),
        ("ctrl-alt-n", Box::new(ws::NewNote), Some(WORKSPACE)),
        ("f5", Box::new(ws::StartDebugging), Some(WORKSPACE)),
        ("shift-f5", Box::new(ws::StopDebugging), Some(WORKSPACE)),
        ("f6", Box::new(ws::PauseDebugging), Some(WORKSPACE)),
        ("f10", Box::new(ws::StepOver), Some(WORKSPACE)),
        ("f11", Box::new(ws::StepInto), Some(WORKSPACE)),
        ("shift-f11", Box::new(ws::StepOut), Some(WORKSPACE)),
        ("f9", Box::new(editor::ToggleBreakpoint), Some(EDITOR)),
        (
            "ctrl-alt-b",
            Box::new(ws::ToggleNotesPanel),
            Some(WORKSPACE),
        ),
        ("ctrl-shift-v", Box::new(ws::TogglePreview), Some(EDITOR)),
        ("ctrl-alt-t", Box::new(ws::SearchTags), Some(WORKSPACE)),
        ("ctrl-shift-`", Box::new(ws::NewTerminal), Some(WORKSPACE)),
        ("up", Box::new(picker::SelectPrev), Some(PICKER)),
        ("down", Box::new(picker::SelectNext), Some(PICKER)),
        ("enter", Box::new(picker::Confirm), Some(PICKER)),
        ("escape", Box::new(picker::Dismiss), Some(PICKER)),
        ("secondary-f", Box::new(editor::Find), Some(EDITOR)),
        ("f12", Box::new(editor::FollowLink), Some(EDITOR)),
        (
            "secondary-h",
            Box::new(editor::FindAndReplace),
            Some(EDITOR),
        ),
        (
            "secondary-f",
            Box::new(settings::FocusSearch),
            Some(SETTINGS),
        ),
        ("escape", Box::new(settings::Back), Some(SETTINGS)),
        ("up", Box::new(settings::PreviousPage), Some(SETTINGS)),
        ("down", Box::new(settings::NextPage), Some(SETTINGS)),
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
    // after the text-field copy: line commands mean nothing in a one-line field
    bindings.extend(preset.bindings());
    // last, so they win over the editor's own keys while suggestions are open
    const COMPLETING: &str = "Editor && completing";
    bindings.extend([
        (
            "down",
            Box::new(editor::CompletionNext) as Box<dyn Action>,
            Some(COMPLETING),
        ),
        ("up", Box::new(editor::CompletionPrev), Some(COMPLETING)),
        (
            "enter",
            Box::new(editor::ConfirmCompletion),
            Some(COMPLETING),
        ),
        ("tab", Box::new(editor::ConfirmCompletion), Some(COMPLETING)),
        (
            "escape",
            Box::new(editor::CancelCompletion),
            Some(COMPLETING),
        ),
    ]);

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

/// "Ctrl+Shift+P", "Ctrl+K Ctrl+T": how a binding is written in menus and docs.
/// Uses the binding as written, not GPUI's layout-mapped display, which on a
/// Russian layout turns `Ctrl+,` into `ctrl-shift-.`.
pub fn binding_label(binding: &KeyBinding) -> String {
    binding
        .keystrokes()
        .iter()
        .map(|k| keystroke_label(k.inner()))
        .collect::<Vec<_>>()
        .join(" ")
}

fn keystroke_label(k: &gpui::Keystroke) -> String {
    let m = k.modifiers;
    let mut parts: Vec<String> = Vec::new();
    if m.control {
        parts.push("Ctrl".into());
    }
    if m.platform {
        parts.push(
            if cfg!(target_os = "macos") {
                "Cmd"
            } else {
                "Win"
            }
            .into(),
        );
    }
    if m.alt {
        parts.push("Alt".into());
    }
    if m.shift {
        parts.push("Shift".into());
    }
    let key = match k.key.as_str() {
        "enter" => "Enter".to_owned(),
        "escape" => "Esc".to_owned(),
        "backspace" => "Backspace".to_owned(),
        "delete" => "Delete".to_owned(),
        "tab" => "Tab".to_owned(),
        "space" => "Space".to_owned(),
        "pageup" => "PageUp".to_owned(),
        "pagedown" => "PageDown".to_owned(),
        "home" => "Home".to_owned(),
        "end" => "End".to_owned(),
        "up" => "↑".to_owned(),
        "down" => "↓".to_owned(),
        "left" => "←".to_owned(),
        "right" => "→".to_owned(),
        key => key.to_uppercase(),
    };
    parts.push(key);
    parts.join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        fn label(keys: &'static str) -> String {
            keys.split(' ')
                .map(|k| keystroke_label(&gpui::Keystroke::parse(k).unwrap()))
                .collect::<Vec<_>>()
                .join(" ")
        }
        assert_eq!(label("ctrl-,"), "Ctrl+,");
        assert_eq!(label("ctrl-shift-p"), "Ctrl+Shift+P");
        assert_eq!(label("ctrl-k ctrl-t"), "Ctrl+K Ctrl+T");
        assert_eq!(label("shift-f3"), "Shift+F3");
        assert_eq!(label("ctrl-`"), "Ctrl+`");
    }
}
