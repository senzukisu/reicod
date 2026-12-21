# 🏗 Architecture

[Русская версия](ru/architecture.md)

The rule is simple: anything that can be checked without a window lives in a crate that
doesn't know about GPUI, and has tests. The app turns events into calls to that core and
draws the result. GPUI is still before 1.0, so when its API changes, only the app, the
theme and the installer have to follow.

```text
reicod-app ──► reicod-ui ──► gpui
     │
     ├──► reicod-editor      ropey, unicode-segmentation
     ├──► reicod-syntax      tree-sitter (+ reicod-editor)
     ├──► reicod-notes
     ├──► reicod-workspace   ignore, git
     ├──► reicod-terminal    alacritty_terminal
     ├──► reicod-dap
     ├──► reicod-github      ureq
     ├──► reicod-settings    toml, toml_edit
     ├──► reicod-discord
     └──► reicod-explorer

reicod-setup ──► reicod-ui, reicod-explorer   (the installer, carries reicod.exe)
```

| Crate | What's inside |
|---|---|
| `reicod-editor` | the text buffer, selection, undo, search, the line diff for git marks |
| `reicod-syntax` | the language registry, parsing, highlighting |
| `reicod-notes` | `[[links]]`, tags, backlinks, links into code, Markdown for the preview |
| `reicod-workspace` | the file tree, split layout, fuzzy and project search, everything git |
| `reicod-terminal` | a shell in a PTY, the screen, colors, key encoding |
| `reicod-dap` | the debugger protocol, adapters, `.reicod/debug.toml` |
| `reicod-github` | sign-in, gists, releases, deciding which side of a sync is newer |
| `reicod-settings` | the `settings.toml` model, edits that keep comments, the data folder |
| `reicod-discord` | the Discord status and its templates |
| `reicod-explorer` | *Open with ReiCod* in the Explorer menu |
| `reicod-ui` | the theme |
| `reicod-app` | windows, panels, the editor view, keys, translations |
| `reicod-setup` | the installer and uninstaller |

## Where to look in the app

| To change | Open |
|---|---|
| How code is drawn, the minimap, scrollbars | `editor_view/element.rs` |
| What the editor does on a key or a click | `editor_view.rs` |
| Shortcuts and presets | `keymap.rs` |
| A page of the settings | `settings_window/pages.rs` |
| Tabs and the start screen | `pane.rs` |
| The window as a whole, menus and panels | `workspace.rs`, `title_bar.rs` |
| Ukrainian strings | `i18n_uk.rs` |

## The editor

**The buffer** is a `ropey::Rope`, so typing in the middle of a big file is cheap, and so
is a copy for a background thread. Inside, a line always ends in `\n`; CRLF and BOM are
remembered on open and written back on save. Saving writes a temporary file and renames
it, so a crash halfway can't cut your file short.

**Positions** are counted in `char`s. GPUI lays lines out in UTF-8 bytes and the system
types in UTF-16, so conversions happen only at those edges. The cursor moves by grapheme
and never stops inside `é` or an emoji.

**Undo** keeps edits, not copies of the text. Typing in a row is one step; a space, Enter,
a paste or a cursor move starts the next one.

**Text input** goes through `EntityInputHandler`, not key events, so every layout, IME and
the emoji panel just work. Command keys are actions tied to a context (`Editor`,
`FileTree`, `Settings`), which is why `↑` can mean different things in each.

## What keeps it fast

- Only visible lines are laid out.
- The buffer logs recent edits, and tree-sitter parses again only what they touched.
- Highlights of the lines on screen are kept until the text changes, so scrolling and a
  blinking cursor don't ask for them again. The minimap keeps its lines the same way.
- The diff against the last commit is computed in the background.
- The git panel looks for changes only while the window is active.
- The Markdown preview redraws when the text or the cursor line changes, not every frame.

## Notes

`Vault` indexes a folder of Markdown files: who links where, which tags there are. A link
into code stores a file and a name, `[[src/main.rs#run]]`. The name is looked up when you
follow the link, so it holds when the lines around it move.

## Git and GitHub

The title bar reads the branch from `.git/HEAD` without starting a process. Everything
else runs the `git` program in the background, with no console window and no password
prompt to hang on. Tests make throwaway repositories.

Signing in uses GitHub's device flow, and the token is kept in the Windows Credential
Manager. It's forgotten when you sign out or when GitHub rejects it; being offline
doesn't sign you out. What gets synced, and where, is in [settings.md](settings.md#sync).

## Terminal and debugger

`reicod-terminal` runs the shell in a PTY (ConPTY on Windows) with `alacritty_terminal`
as the screen. The app gets a `Snapshot` of cells with colors already worked out, and
sends bytes back.

`reicod-dap` speaks the Debug Adapter Protocol, the one VS Code and Zed use, so adding a
language mostly means knowing how to start its adapter.

## Settings and languages

`settings.toml` is read again when the window gets focus or when you save the file in
ReiCod. The theme, languages and keys are then rebuilt. A file with a mistake changes
nothing. The data lives in a `data` folder next to the program if there is one.

Interface strings are written in place, `t("рус", "eng")`, and Ukrainian is looked up by
the Russian text. A test goes through the sources and fails if a translation is missing.

## The installer

`reicod-setup` is a small GPUI app with a compressed `reicod.exe` inside. It unpacks the
program, creates `data\`, leaves itself there as `uninstall.exe`, makes shortcuts and an
uninstall entry under `HKCU`, so it needs no admin rights. Installing and removing are
plain functions, tested on a temporary folder.
