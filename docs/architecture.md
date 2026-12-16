# 🏗 Architecture

[Русская версия](ru/architecture.md)

Anything that can be checked without a window lives in crates that don't depend on
GPUI, and it has tests. The UI only turns events into calls to that core and draws
the result. A side benefit: GPUI is still pre-1.0, so if its API breaks, only
`reicod-app` needs rewriting.

```text
reicod-app ──► reicod-ui ──► gpui
     │
     ├──► reicod-editor      ropey, unicode-segmentation
     ├──► reicod-syntax      tree-sitter (+ reicod-editor)
     ├──► reicod-settings    toml, toml_edit
     ├──► reicod-terminal    alacritty_terminal
     ├──► reicod-workspace   ignore, git
     └──► reicod-github      ureq

reicod-setup ──► reicod-ui   (the installer, embeds reicod.exe)
```

| Crate | What's inside |
|---|---|
| `reicod-editor` | `Buffer`, `Selection`, `History`, `EditorState`, search, line commands |
| `reicod-syntax` | language registry, parsing and highlighting |
| `reicod-settings` | the `settings.toml` model, edits that keep comments, the data folder |
| `reicod-terminal` | a shell in a PTY, the terminal screen, colors, key encoding |
| `reicod-workspace` | file tree, split layout, fuzzy search, branches/stashes/worktrees |
| `reicod-github` | device-flow sign-in, the user and avatar API |
| `reicod-ui` | the theme |
| `reicod-app` | window, tabs, editor, palette, terminal, settings, keys, i18n |
| `reicod-setup` | installer and uninstaller |

## Editor

**Buffer.** A `ropey::Rope`, so inserting in the middle of a big file is O(log n).
Internally the text always uses `\n`. CRLF and BOM are remembered on open and written
back on save. Saving goes through a temp file and a rename, so a crash mid-write can't
truncate the file.

**Positions** are `char` indices. GPUI lays out lines in UTF-8 bytes and the system input
works in UTF-16, so conversions happen only at those edges.

**The cursor** moves by grapheme, so it never lands inside `é` or an emoji.

**Undo** stores edits, not snapshots. Consecutive typing is merged into one step; space,
Enter, paste and cursor moves start a new one. An IME composition is one step.

## UI

`EditorView` is an entity holding the editor state and scroll position. Each frame,
`EditorElement` lays out only the visible lines and keeps that layout to map clicks to
text positions and to place the IME candidate window.

Text comes through `EntityInputHandler`, not key events, so any layout, IME and the
emoji panel work without special cases. Command keys are actions bound to contexts
(`Editor`, `FileTree`, `Workspace`, …), which is why `↑` means different things in the
tree and the editor. The keymap is rebuilt when the preset changes.

The title bar menus dispatch the same actions as the shortcuts and read their labels
from the keymap, so the two can't drift apart. The labels come from the binding as
written; GPUI's own display maps keys through the current layout, which on a Russian
layout turned `Ctrl+,` into `ctrl-shift-.`.

**Tabs and splits.** A `Pane` is a row of tabs. The layout is a tree of rows and columns,
`PaneGroup<T>` in `reicod-workspace`. It knows nothing about GPUI, so splitting and
collapsing are unit-tested.

**Search.** A `SearchQuery` compiles to one regex (plain text is escaped). Matches are
recomputed only when the query or the buffer version changes. *Replace all* is one
undo step.

**Language.** `t("рус", "eng")` picks a string by the current interface language. That
language is a global flag set from `[ui] language` or the system locale.

## Git and GitHub

The title bar reads the branch straight from `.git/HEAD`, with no process spawned.
Branches, stashes and worktrees go through the `git` CLI (`git_cli.rs`), run off the UI
thread and without a console window. Tests build throwaway repositories.

Signing in uses the OAuth device flow, or the GitHub CLI token if there's no client ID.
The token is stored with `cx.write_credentials`, which is the Windows Credential
Manager on Windows.

## Terminal

`reicod-terminal` owns an `alacritty_terminal::Term`, which handles VT parsing and
scrollback, plus its I/O thread with the PTY (ConPTY on Windows). It hands out a
`Snapshot` of visible cells with resolved colors and takes bytes back. Key encoding and
the 256-color table live there too and are tested. One test runs a real process.

## Highlighting

The buffer keeps a log of recent edits in bytes and points. `Syntax` uses it for
`tree.edit` plus an incremental reparse; if the log was trimmed, it reparses from
scratch. Highlights are queried for visible lines only, and overlapping captures are
flattened: an inner node wins over an outer one.

## Settings

`SettingsStore` is a global with the current `Settings`. The file is re-read when the
window gets focus and when `settings.toml` is saved inside ReiCod. After a load the
theme, the language registry, the interface language and the keymap are rebuilt.

`config_dir()` prefers a `data` folder next to the executable. That's how the installer
and the portable zip keep everything in one place.

## Installer

`reicod-setup` is a small GPUI app with `reicod.exe` embedded at build time. It copies
the program into the chosen folder, creates `data\`, copies itself there as
`uninstall.exe`, makes shortcuts through the Windows Script Host and writes an
uninstall entry under `HKCU`. No admin rights are needed. The install and uninstall
steps are plain functions with tests that use a temp folder.
