<div align="center">

<img src="assets/icon.png" width="112" alt="ReiCod">

# ReiCod

**Your code and the notes about it, in one fast window.**

A native code editor written in Rust and drawn on the GPU,<br>
growing into an Obsidian-style notes app that understands your code.

[![Release](https://img.shields.io/github/v/release/senzukisu/reicod?style=flat-square&color=74ade8)](https://github.com/senzukisu/reicod/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/senzukisu/reicod/total?style=flat-square&color=a1c181)](https://github.com/senzukisu/reicod/releases)
![Platform](https://img.shields.io/badge/platform-Windows-b477cf?style=flat-square)
![Rust](https://img.shields.io/badge/rust-1.100%2B-d19a66?style=flat-square)
[![License](https://img.shields.io/badge/license-MIT-6eb4bf?style=flat-square)](LICENSE)

### [⬇ Download for Windows](https://github.com/senzukisu/reicod/releases/latest)

[Website](https://senzukisu.github.io/reicod/) · [Tour](#-a-quick-tour) · [Install](#-install) · [Roadmap](#-roadmap) · [Docs](#-docs) · [Русский 🇷🇺](docs/ru/README.md)

<br>

<img src="assets/promo/reicod-promo.gif" width="880" alt="ReiCod in action">

<sub>Full clip: <a href="assets/promo/reicod-promo.mp4">reicod-promo.mp4</a></sub>

</div>

---

## ✨ Why ReiCod

Your code lives in an editor, and the thinking behind it ends up in Notion, Obsidian
or a `notes.txt` nobody opens. ReiCod keeps both in one window and links them: a note
can point at a function, and the link still finds it after the code around it changes.
Notes for branches and tasks from TODOs come next.

What's already here:

<table>
<tr>
<td width="50%" valign="top">

### ⚡ Fast by default
Native Rust on [GPUI](https://gpui.rs), the GPU UI framework behind Zed. It opens
instantly and stays smooth on big files: only the visible lines get drawn, and only
what you changed gets parsed again.

</td>
<td width="50%" valign="top">

### 🎨 29 languages
Tree-sitter highlighting for Rust, Python, TypeScript, Go, C/C++, C#, Java, Kotlin,
SQL and more. Need another? Drop a folder with `config.toml` and `highlights.scm`
into `languages/`.

</td>
</tr>
<tr>
<td valign="top">

### 🧭 Gets out of your way
Tabs, splits, the command palette, a fuzzy file finder, and find and replace with
regex. Shortcut presets from **VS Code, JetBrains or Sublime Text**.

</td>
<td valign="top">

### 🖥 Terminal built in
`` Ctrl+` `` opens PowerShell, cmd, Git Bash or WSL right in your project. Colors,
tabs and full-screen programs like `vim` and `htop` work.

</td>
</tr>
<tr>
<td valign="top">

### 🌿 Git panel and the title bar
`Ctrl+Shift+G` opens the changes: stage files, commit, amend, pull and push, settle
conflicts and look through the history. The title bar switches or creates branches,
pops stashes and jumps between worktrees.

</td>
<td valign="top">

### 🐞 A real debugger
Breakpoints, stepping, the call stack and variables over DAP: Python, Rust, C/C++ and
Go out of the box. Git marks changed lines and shows who wrote the one you're on.

</td>
</tr>
<tr>
<td valign="top">

### 📝 Notes that link up
Every Markdown file is a note. `[[Links]]` to notes and to code, with suggestions as
you type, backlinks, `#tags` and a live preview next to the text.

</td>
<td valign="top">

### ☁️ Sync through GitHub
Sign in and your settings follow you to every computer. **My notes** live in your
private repository and stay the same everywhere. Publish a note to share it: it opens on
the ReiCod website by its link, and nobody finds it without one.

</td>
</tr>
<tr>
<td valign="top">

### 🎛 Settings you can find
One search for everything, by words or by the name of the key. See what you've changed
and put any of it back with a click. It's all one `settings.toml` underneath.

</td>
<td valign="top">

### 🌍 English, Russian, Ukrainian
The interface in all three, the docs in English and Russian. It follows your system
language, or you can pick one in Settings → Appearance.

</td>
</tr>
</table>

## 👀 A quick tour

<table>
<tr>
<td width="50%"><img src="assets/promo/editor.png" alt="Editor"></td>
<td width="50%"><img src="assets/promo/palette.png" alt="Command palette"></td>
</tr>
<tr>
<td align="center"><b>The editor.</b> JetBrains Mono built in, tree-sitter colors.</td>
<td align="center"><b>Command palette.</b> <code>Ctrl+Shift+P</code>, every command with its keys.</td>
</tr>
<tr>
<td><img src="assets/promo/terminal.png" alt="Terminal"></td>
<td><img src="assets/promo/branches.png" alt="Branch switcher"></td>
</tr>
<tr>
<td align="center"><b>Terminal.</b> Tabs, colors, your shell of choice.</td>
<td align="center"><b>Branches.</b> Type a name to create one.</td>
</tr>
<tr>
<td><img src="assets/promo/search.png" alt="Project search"></td>
<td><img src="assets/promo/git.png" alt="Git panel"></td>
</tr>
<tr>
<td align="center"><b>Project search.</b> <code>Ctrl+Shift+F</code>, notes and code in one list.</td>
<td align="center"><b>Git panel.</b> <code>Ctrl+Shift+G</code>, review, commit and push.</td>
</tr>
<tr>
<td><img src="assets/promo/notes.png" alt="Notes"></td>
<td><img src="assets/promo/account.png" alt="Account menu"></td>
</tr>
<tr>
<td align="center"><b>Notes.</b> Markdown, tasks, links into the code, backlinks.</td>
<td align="center"><b>GitHub account.</b> Notes and settings sync between computers.</td>
</tr>
<tr>
<td><img src="assets/promo/start.png" alt="Start screen"></td>
<td><img src="assets/promo/settings.png" alt="Settings"></td>
</tr>
<tr>
<td align="center"><b>Start screen.</b> What to do next, with its keys. It snows until January 10.</td>
<td align="center"><b>Settings.</b> Find any by a couple of words, undo a change with a click.</td>
</tr>
</table>

## 📦 Install

**Installer.** Download `ReiCod-Setup-0.4.3.exe` from the
[latest release](https://github.com/senzukisu/reicod/releases/latest) and run it.
Pick a folder (the default is `%LOCALAPPDATA%\Programs\ReiCod`), and everything stays
inside it:

```text
ReiCod\
├─ reicod.exe
├─ uninstall.exe
└─ data\          ← settings and your languages
```

**Updates come by themselves.** ReiCod checks for a new release at startup. Click
*Update to …* in the title bar and it downloads, installs and restarts.

To remove ReiCod, use *Settings → Apps* or run `uninstall.exe`. It asks whether to
keep your settings.

**Portable.** Unzip `ReiCod-0.4.3-portable.zip` anywhere, even onto a USB stick. Settings
go into the `data` folder next to the program.

> [!NOTE]
> Windows 10 and 11 only for now. The code is cross-platform; macOS and Linux builds
> are planned for 1.0.

> [!TIP]
> Windows SmartScreen may warn about a new, unsigned app. Click **More info → Run anyway**.

<details>
<summary><b>Build from source</b></summary>

You need Rust 1.100+ (`rustup update stable`) and the MSVC toolchain on Windows.

```powershell
cargo run --release -- C:\path\to\project
cargo test --workspace
```

</details>

## ⌨️ First steps

| Keys | What |
|---|---|
| `Ctrl+O` | Open a folder |
| `Ctrl+P` | Open a file by name |
| `Ctrl+Shift+P` | All commands |
| `` Ctrl+` `` | Terminal |
| `Ctrl+\` | Split right |
| `Ctrl+,` | Settings |

Coming from another editor? Go to Settings → **Keyboard shortcuts** → *Base keymap*.
The full list is in [docs/keymap.md](docs/keymap.md).

## 🗺 Roadmap

| | Version | What |
|:-:|---|---|
| ✅ | **0.1** | Window, file tree, editor, IME |
| ✅ | **0.2** | Highlighting, tabs, splits, palette, find & replace, terminal, settings |
| ✅ | **0.2.2** | Installer, auto-updates, English UI, GitHub sign-in, git switcher, keymap presets |
| ✅ | **0.3** «Marginalia» | **Notes:** `[[wiki links]]`, backlinks, tags, live preview. **Debugger** over DAP. **Git gutter** and inline blame. *Open with ReiCod* in Explorer. Discord status |
| ✅ | **0.4** «Wayfinder» | Links from notes into code that survive refactors, one search for both. **Minimap** and scrollbars. **Git panel:** staging, commits, history, conflicts. **Sync** through your GitHub account: settings and notes on every computer, your ReiCod profile on the website, publishing notes |
| 🔜 | **0.5** «Almanac» | TODOs as tasks, a note per branch, daily notes |
| | 0.6 | Templates, `/` commands, quick note, **custom themes** |
| | 0.7 | LSP, an AI agent panel, running code blocks from notes |
| | 0.8 | Note graph, **extensions** (languages, themes and commands in WASM) |
| | 0.9 «Commons» | Working together: live co-editing with a link, pull request reviews in the editor |
| | 1.0 «Keystone» | Stable: macOS and Linux builds, speed targets checked in CI, a frozen format for settings, links and extensions, import from Obsidian and VS Code, screen reader support |

## 📚 Docs

- [Keyboard shortcuts](docs/keymap.md)
- [Settings and custom languages](docs/settings.md)
- [How the code is organized](docs/architecture.md)
- [Changelog](CHANGELOG.md)
- 🇷🇺 [Документация на русском](docs/ru/README.md)

## 🤝 Contributing

Found a bug or missing something? [Open an issue](https://github.com/senzukisu/reicod/issues/new).
In ReiCod, Help → *Report a bug* leads to the same place.

<div align="center">
<br>
<sub>MIT licensed · JetBrains Mono under the SIL Open Font License · made with 🦀</sub>
</div>
